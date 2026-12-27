// The lab's eyes and hands: starts one program at a time and watches it from
// outside, the same way whatever runs it.
//
//   labagent <socket>
//
// It runs as a launchd job in the logged-in user's graphical session, because a
// shell (over SSH, say) may have no access to the window server, and because
// every program then starts from the same clean environment. It connects to the
// socket the lab listens on, answers one JSON request per line, and ends, with
// everything it started, when the socket closes.
//
// It only ever counts or stops processes of the lab's own Wine prefixes, and
// tells them by the server folder they have open: other Wines, and CrossOver
// itself, may be in use beside it. It reads nothing from the
// screen but the window list, and takes a picture of a test's own window only
// when screen recording is already allowed; it never asks for permission.

import CoreGraphics
import Darwin
import Foundation
import ScreenCaptureKit

typealias Record = [String: Any]

func now() -> UInt64 { clock_gettime_nsec_np(CLOCK_UPTIME_RAW) }
func ms(_ from: UInt64, _ to: UInt64) -> Double { (Double(to) - Double(from)) / 1e6 }

// MARK: - Processes

struct Sample {
  var cpu: UInt64 = 0  // nanoseconds
  var footprint: UInt64 = 0
  var peak: UInt64 = 0
}

let timebase: Double = {
  var info = mach_timebase_info_data_t()
  mach_timebase_info(&info)
  return Double(info.numer) / Double(info.denom)
}()

func usage(_ pid: pid_t) -> Sample? {
  var info = rusage_info_v4()
  let result = withUnsafeMutablePointer(to: &info) { pointer in
    pointer.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(pid, RUSAGE_INFO_V4, $0) }
  }
  guard result == 0 else { return nil }
  // The times are in Mach ticks, not nanoseconds, on Apple silicon.
  return Sample(
    cpu: UInt64(Double(info.ri_user_time + info.ri_system_time) * timebase),
    footprint: info.ri_phys_footprint, peak: info.ri_lifetime_max_phys_footprint)
}

func path(of pid: pid_t) -> String {
  var buffer = [CChar](repeating: 0, count: 4096)
  return proc_pidpath(pid, &buffer, 4096) > 0 ? String(cString: buffer) : ""
}

func processIDs() -> [pid_t] {
  var ids = [pid_t](repeating: 0, count: 8192)
  let count = proc_listallpids(&ids, Int32(ids.count * MemoryLayout<pid_t>.size))
  return Array(ids.prefix(Int(max(count, 0)))).filter { $0 > 0 }
}

func arguments(of pid: pid_t) -> [String] {
  var name = [CTL_KERN, KERN_PROCARGS2, pid]
  var size = 0
  guard sysctl(&name, 3, nil, &size, nil, 0) == 0, size > 4 else { return [] }
  var data = [UInt8](repeating: 0, count: size)
  guard sysctl(&name, 3, &data, &size, nil, 0) == 0, size > 4 else { return [] }
  let count = data.withUnsafeBytes { Int($0.load(as: Int32.self)) }
  var at = 4
  while at < size, data[at] != 0 { at += 1 }  // the executable's path
  while at < size, data[at] == 0 { at += 1 }
  var found: [String] = []
  while found.count < count, at < size {
    let end = data[at..<size].firstIndex(of: 0) ?? size
    found.append(String(decoding: data[at..<end], as: UTF8.self))
    at = end + 1
  }
  return found
}

/// Rosetta marks the processes it translates.
func isTranslated(_ pid: pid_t) -> Bool {
  var name = [CTL_KERN, KERN_PROC, KERN_PROC_PID, pid]
  var info = kinfo_proc()
  var size = MemoryLayout<kinfo_proc>.size
  guard sysctl(&name, 4, &info, &size, nil, 0) == 0, size > 0 else { return false }
  return info.kp_proc.p_flag & 0x20000 != 0  // P_TRANSLATED
}

/// The files mapped into a process whose names say which renderer it loaded.
func graphicsImages(of pid: pid_t) -> [String] {
  let telling = ["d3d", "dxgi", "metal", "moltenvk", "vulkan", "opengl", "dxvk", "dxmt", "winemac", "winedmo"]
  var found = Set<String>()
  mapped(pid) { name in
    let file = (name as NSString).lastPathComponent.lowercased()
    if telling.contains(where: file.contains) || name.contains("/AGXMetal") { found.insert(name) }
    return false
  }
  return found.sorted()
}

func mapped(_ pid: pid_t, _ use: (String) -> Bool) {
  var address: UInt64 = 0
  var info = proc_regionwithpathinfo()
  for _ in 0..<200_000 {
    let size = proc_pidinfo(pid, PROC_PIDREGIONPATHINFO, address, &info, Int32(MemoryLayout<proc_regionwithpathinfo>.size))
    guard size > 0 else { return }
    let name = withUnsafeBytes(of: &info.prp_vip.vip_path) { String(cString: $0.bindMemory(to: CChar.self).baseAddress!) }
    if !name.isEmpty, use(name) { return }
    let next = info.prp_prinfo.pri_address + info.prp_prinfo.pri_size
    guard next > address else { return }
    address = next
  }
}

/// A Wine prefix, and how to tell its processes: they all work in, or map
/// memory from, the folder its wineserver named after the prefix's inode.
struct Prefix {
  let folder: String
  let server: String

  init(_ path: String) {
    folder = path + "/"
    var about = stat()
    server = stat(path, &about) == 0 ? String(format: "/.wine-%d/server-%llx-%llx", getuid(), UInt64(UInt32(bitPattern: about.st_dev)), about.st_ino) : "/no-such-prefix/"
  }

  func owns(_ pid: pid_t) -> Bool {
    var about = proc_vnodepathinfo()
    if proc_pidinfo(pid, PROC_PIDVNODEPATHINFO, 0, &about, Int32(MemoryLayout<proc_vnodepathinfo>.size)) > 0 {
      let current = withUnsafeBytes(of: &about.pvi_cdir.vip_path) { String(cString: $0.bindMemory(to: CChar.self).baseAddress!) }
      if current.contains(server) || current.hasPrefix(folder) { return true }
    }
    var found = false
    mapped(pid) { name in
      found = name.contains(server)
      return found
    }
    return found
  }
}

final class Tracked {
  let pid: pid_t
  let path: String
  let seen: UInt64
  var arguments: [String] = []
  var translated = false
  var last = Sample()
  var peak: UInt64 = 0
  var gone = false
  var ours = false
  var askAgain: UInt64 = 0
  init(_ pid: pid_t, _ path: String, _ seen: UInt64) { (self.pid, self.path, self.seen) = (pid, path, seen) }
}

/// What a runner's own script may be before it becomes the runner.
let interpreters: Set = ["/usr/bin/sandbox-exec", "/usr/bin/perl", "/usr/bin/perl5.34", "/bin/bash", "/bin/sh", "/bin/zsh", "/usr/bin/env"]

/// The processes of one runner in one prefix: those whose executable lives in
/// its folder and that have the prefix's server open. Wine hands its processes
/// to launchd and rewrites their environment, so neither the parent nor a
/// variable can tell whose they are.
final class Watcher {
  let root: String
  let prefix: Prefix
  private var ignored = Set<pid_t>()
  private var candidates: [pid_t: Tracked] = [:]
  /// The process the lab started itself, which is ours whatever it has open.
  var launcher: pid_t = 0
  /// Collects the launcher when it ends; until then it still counts as there.
  var reaps = false

  init(root: String, prefix: Prefix) { (self.root, self.prefix) = (root, prefix) }

  func scan() {
    var status: Int32 = 0
    if reaps, waitpid(launcher, &status, WNOHANG) == launcher { reaps = false }
    let all = processIDs()
    let present = Set(all)
    ignored.formIntersection(present)
    let time = now()
    for pid in all where !ignored.contains(pid) {
      if let known = candidates[pid] {
        if known.gone { continue }
        // Wine sets the arguments some time after it starts, late on a busy Mac.
        // An ending process has none left to read; keep what it had.
        if time - known.seen < 5_000_000_000, case let line = arguments(of: pid), !line.isEmpty { known.arguments = line }
      } else {
        let executable = path(of: pid)
        // Wine runs each program through a hard link to its loader that has the
        // program's name. The system may report any of a file's links for any
        // process, so such a path only makes a candidate; the prefix decides.
        guard executable.hasPrefix(root) || executable.contains("/winetemp-") else {
          if !executable.isEmpty, !interpreters.contains(executable) { ignored.insert(pid) }
          continue
        }
        let process = Tracked(pid, executable, time)
        process.arguments = arguments(of: pid)
        process.translated = isTranslated(pid)
        candidates[pid] = process
      }
      guard let process = candidates[pid] else { continue }
      if !process.ours, time >= process.askAgain {
        process.ours = pid == launcher || prefix.owns(pid)
        process.askAgain = time + max(20_000_000, (time - process.seen) / 2)
      }
      if let sample = usage(pid) {
        process.last = sample
        process.peak = max(process.peak, sample.peak, sample.footprint)
      }
    }
    for process in candidates.values where !present.contains(process.pid) { process.gone = true }
  }

  var tracked: [pid_t: Tracked] { candidates.filter { $0.value.ours } }
  var alive: [Tracked] { candidates.values.filter { $0.ours && !$0.gone } }

  /// Waits for the prefix's processes to end by themselves, then stops the rest.
  func clear(within seconds: Double) -> [String] {
    let start = now()
    repeat {
      scan()
      if alive.isEmpty { return [] }
      usleep(20000)
    } while ms(start, now()) < seconds * 1000
    let left = alive.map { $0.arguments.joined(separator: " ") }
    for process in alive { kill(process.pid, SIGKILL) }
    let killed = now()
    repeat {
      usleep(20000)
      scan()
    } while !alive.isEmpty && ms(killed, now()) < 3000
    return left
  }
}

// MARK: - The machine

func busyCoreSeconds() -> Double {
  var info = host_cpu_load_info()
  var count = mach_msg_type_number_t(MemoryLayout<host_cpu_load_info>.size / MemoryLayout<integer_t>.size)
  let result = withUnsafeMutablePointer(to: &info) {
    $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) { host_statistics(mach_host_self(), HOST_CPU_LOAD_INFO, $0, &count) }
  }
  guard result == KERN_SUCCESS else { return 0 }
  return Double(info.cpu_ticks.0) / 100 + Double(info.cpu_ticks.1) / 100 + Double(info.cpu_ticks.3) / 100  // user, system, nice
}

/// The kernel counts busy time in ticks of 10 ms, and late for some cores, so
/// one reading at each end misleads for a short run. This keeps a trail, and
/// answers for the run and the second before it.
final class LoadTrail {
  private let lock = NSLock()
  private var trail: [(UInt64, Double)] = []

  init() {
    let thread = Thread { [self] in
      while true {
        let entry = (now(), busyCoreSeconds())
        lock.lock()
        trail.append(entry)
        if trail.count > 4000 { trail.removeFirst(1000) }
        lock.unlock()
        usleep(200_000)
      }
    }
    thread.start()
  }

  /// Cores in use on average, less what the run used itself.
  func foreignCores(since start: UInt64, own seconds: Double) -> Double {
    lock.lock()
    defer { lock.unlock() }
    guard let last = trail.last, let first = trail.last(where: { $0.0 + 1_000_000_000 <= start }) ?? trail.first, last.0 > first.0 else { return 0 }
    return max(0, (last.1 - first.1 - seconds) / (Double(last.0 - first.0) / 1e9))
  }
}
let loadTrail = LoadTrail()

/// Whose windows on the screen ask the user for something. Names of owners need no
/// permission, unlike titles.
func prompts() -> [String] {
  let askers: Set = ["UserNotificationCenter", "SecurityAgent", "CoreServicesUIAgent", "universalAccessAuthWarn", "Problem Reporter", "CrossOver", "Software Update"]
  let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [Record] ?? []
  let seen = list.compactMap { entry -> String? in
    guard let owner = entry[kCGWindowOwnerName as String] as? String, askers.contains(owner),
      let box = entry[kCGWindowBounds as String] as? NSDictionary, let bounds = CGRect(dictionaryRepresentation: box),
      bounds.width > 100, bounds.height > 50, (entry[kCGWindowAlpha as String] as? Double ?? 1) > 0
    else { return nil }
    return owner
  }
  return seen.sorted()  // one for each window
}

func machine() -> Record {
  var load = [0.0, 0.0, 0.0]
  getloadavg(&load, 3)
  let session = CGSessionCopyCurrentDictionary() as? Record ?? [:]
  var ids = [CGDirectDisplayID](repeating: 0, count: 16)
  var count: UInt32 = 0
  CGGetOnlineDisplayList(16, &ids, &count)
  let displays = ids.prefix(Int(count)).map { id -> Record in
    let mode = CGDisplayCopyDisplayMode(id)
    return ["builtin": CGDisplayIsBuiltin(id) != 0, "main": CGDisplayIsMain(id) != 0, "asleep": CGDisplayIsAsleep(id) != 0,
      "hz": mode?.refreshRate ?? 0, "width": mode?.pixelWidth ?? 0, "height": mode?.pixelHeight ?? 0]
  }
  let thermal = ["nominal", "fair", "serious", "critical"]
  return [
    "load": load, "thermal": thermal[min(ProcessInfo.processInfo.thermalState.rawValue, 3)],
    "low_power": ProcessInfo.processInfo.isLowPowerModeEnabled,
    "graphical_session": !session.isEmpty,
    "locked": (session["CGSSessionScreenIsLocked"] as? Int ?? 0) != 0,
    "display_awake": displays.contains { $0["asleep"] as? Bool == false },
    "displays": displays, "prompts": prompts(), "screen_recording": CGPreflightScreenCaptureAccess(),
  ]
}

/// How late a plain native thread wakes here: the floor for any runner's Sleep.
func timerControl() -> Record {
  func late(_ micros: UInt32, _ count: Int) -> Double {
    var values: [Double] = []
    for _ in 0..<count {
      let start = now()
      usleep(micros)
      values.append(Double(now() - start) / 1000 - Double(micros))
    }
    return values.sorted()[count / 2]
  }
  var result: Record = [:]
  let thread = Thread {
    let short = late(1000, 40), long = late(16000, 10)
    var policy = thread_time_constraint_policy_data_t(
      period: UInt32(16e6 / timebase), computation: UInt32(1e6 / timebase), constraint: UInt32(4e6 / timebase), preemptible: 1)
    let count = mach_msg_type_number_t(MemoryLayout<thread_time_constraint_policy_data_t>.size / MemoryLayout<integer_t>.size)
    withUnsafeMutablePointer(to: &policy) {
      $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) {
        _ = thread_policy_set(pthread_mach_thread_np(pthread_self()), thread_policy_flavor_t(THREAD_TIME_CONSTRAINT_POLICY), $0, count)
      }
    }
    result = ["sleep_1ms_late_us": short, "sleep_16ms_late_us": long, "realtime_1ms_late_us": late(1000, 40)]
  }
  thread.start()
  while !thread.isFinished { usleep(2000) }
  return result
}

// MARK: - Windows

struct Window {
  let id: CGWindowID
  let pid: pid_t
  let bounds: CGRect
}

func windows(of pids: Set<pid_t>) -> [Window] {
  guard !pids.isEmpty, let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [Record] else { return [] }
  return list.compactMap { entry in
    guard let pid = entry[kCGWindowOwnerPID as String] as? pid_t, pids.contains(pid),
      let id = entry[kCGWindowNumber as String] as? CGWindowID,
      let box = entry[kCGWindowBounds as String] as? NSDictionary, let bounds = CGRect(dictionaryRepresentation: box),
      bounds.width > 8, bounds.height > 8, (entry[kCGWindowAlpha as String] as? Double ?? 1) > 0
    else { return nil }
    return Window(id: id, pid: pid, bounds: bounds)
  }
}

/// A picture of one window of a test, never of the screen.
func picture(of window: CGWindowID, to file: String) -> String {
  guard CGPreflightScreenCaptureAccess() else { return "no screen recording permission" }
  let done = DispatchSemaphore(value: 0)
  var outcome = "timed out"
  Task {
    do {
      let content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
      guard let target = content.windows.first(where: { $0.windowID == window }) else {
        outcome = "the window was gone"
        done.signal()
        return
      }
      let filter = SCContentFilter(desktopIndependentWindow: target)
      let configuration = SCStreamConfiguration()
      configuration.width = Int(target.frame.width) * 2
      configuration.height = Int(target.frame.height) * 2
      configuration.showsCursor = false
      let image = try await SCScreenshotManager.captureImage(contentFilter: filter, configuration: configuration)
      let url = URL(fileURLWithPath: file) as CFURL
      if let destination = CGImageDestinationCreateWithURL(url, "public.png" as CFString, 1, nil) {
        CGImageDestinationAddImage(destination, image, nil)
        outcome = CGImageDestinationFinalize(destination) ? "saved" : "couldn't write the picture"
      }
    } catch { outcome = "\(error)" }
    done.signal()
  }
  _ = done.wait(timeout: .now() + 3)
  return outcome
}

// MARK: - Running

final class Child {
  let pid: pid_t
  let started: UInt64
  let input: Int32
  let output: Int32
  init(pid: pid_t, started: UInt64, input: Int32, output: Int32) {
    (self.pid, self.started, self.input, self.output) = (pid, started, input, output)
  }
}

func spawn(_ request: Record, errors: String) throws -> Child {
  let arguments = request["argv"] as! [String]
  let environment = request["env"] as? [String: String] ?? [:]
  var into: [Int32] = [0, 0], out: [Int32] = [0, 0]
  pipe(&into)
  pipe(&out)
  for descriptor in into + out { _ = fcntl(descriptor, F_SETFD, FD_CLOEXEC) }
  var actions: posix_spawn_file_actions_t?
  posix_spawn_file_actions_init(&actions)
  posix_spawn_file_actions_adddup2(&actions, into[0], 0)
  posix_spawn_file_actions_adddup2(&actions, out[1], 1)
  posix_spawn_file_actions_addopen(&actions, 2, errors, O_WRONLY | O_CREAT | O_TRUNC, 0o644)
  if let folder = request["cwd"] as? String { posix_spawn_file_actions_addchdir(&actions, folder) }
  var attributes: posix_spawnattr_t?
  posix_spawnattr_init(&attributes)
  posix_spawnattr_setflags(&attributes, Int16(POSIX_SPAWN_SETPGROUP | POSIX_SPAWN_CLOEXEC_DEFAULT))
  posix_spawnattr_setpgroup(&attributes, 0)
  defer {
    posix_spawn_file_actions_destroy(&actions)
    posix_spawnattr_destroy(&attributes)
    close(into[0])
    close(out[1])
  }
  var argv = arguments.map { strdup($0) } + [nil]
  var envp = environment.map { strdup("\($0.key)=\($0.value)") } + [nil]
  defer { (argv + envp).forEach { free($0) } }
  var pid: pid_t = 0
  let started = now()
  let result = posix_spawn(&pid, arguments[0], &actions, &attributes, &argv, &envp)
  guard result == 0 else {
    close(into[1])
    close(out[0])
    throw NSError(domain: "spawn", code: Int(result), userInfo: [NSLocalizedDescriptionKey: String(cString: strerror(result))])
  }
  return Child(pid: pid, started: started, input: into[1], output: out[0])
}

/// Reads lines and stamps each one as it arrives.
final class Reader {
  private let lock = NSLock()
  private var lines: [(UInt64, String)] = []
  private var ended = false
  private static let most = 200_000

  init(_ descriptor: Int32) {
    let thread = Thread { [self] in
      var pending = [UInt8](), buffer = [UInt8](repeating: 0, count: 65536)
      while true {
        let count = read(descriptor, &buffer, buffer.count)
        if count < 0, errno == EINTR { continue }
        let time = now()
        lock.lock()
        if count > 0 { pending.append(contentsOf: buffer[0..<count]) }
        var from = 0
        while let end = pending[from...].firstIndex(of: 10) {
          if lines.count < Self.most { lines.append((time, String(decoding: pending[from..<end], as: UTF8.self))) }
          from = end + 1
        }
        pending.removeFirst(from)
        if count <= 0 {
          if !pending.isEmpty { lines.append((time, String(decoding: pending, as: UTF8.self))) }
          ended = true
        }
        lock.unlock()
        if count <= 0 { break }
      }
      close(descriptor)
    }
    thread.qualityOfService = .userInteractive
    thread.start()
  }

  func snapshot() -> (lines: [(UInt64, String)], ended: Bool) {
    lock.lock()
    defer { lock.unlock() }
    return (lines, ended)
  }
}

func ended(_ pid: pid_t) -> Record? {
  var status: Int32 = 0
  guard waitpid(pid, &status, WNOHANG) == pid else { return nil }
  let signal = status & 0x7f
  return signal == 0 ? ["exit_code": Int((status >> 8) & 0xff)] : ["signal": Int(signal)]
}

/// How many frames frametap has noted so far; see capture/frametap.h.
func framesNoted(in file: String) -> Int32 {
  let descriptor = open(file, O_RDONLY)
  guard descriptor >= 0 else { return 0 }
  defer { close(descriptor) }
  var count: Int32 = 0
  return pread(descriptor, &count, 4, 4) == 4 ? count : 0
}

/// The services a prefix shares, which outlive the program under test.
func isService(_ process: Tracked) -> Bool {
  let line = process.arguments.joined(separator: " ").lowercased()
  let names = ["wineserver", "services.exe", "winedevice.exe", "plugplay.exe", "svchost.exe", "explorer.exe", "rpcss.exe", "tabtip.exe", "hold-"]
  return names.contains { line.contains($0) || process.path.lowercased().hasSuffix($0) }
}

func run(_ request: Record) -> Record {
  let root = request["root"] as! String
  let marker = request["marker"] as! String  // in the program's arguments, and nowhere else
  let executable = (request["executable"] as! String).lowercased()
  let timeout = request["timeout_ms"] as? Double ?? 60000
  let stopAfter = request["stop_after_ms"] as? Double
  let stopAfterFrame = request["stop_after_first_frame_ms"] as? Double
  let watcher = Watcher(root: root, prefix: Prefix(request["prefix"] as! String))
  let before = machine()
  var servicesBefore: UInt64 = 0
  watcher.scan()
  let early = Set(watcher.tracked.keys)
  for process in watcher.tracked.values { servicesBefore += process.last.cpu }

  let child: Child
  do { child = try spawn(request, errors: request["stderr"] as! String) } catch {
    return ["launched": false, "error": "\(error.localizedDescription)", "machine_before": before]
  }
  close(child.input)
  watcher.launcher = child.pid
  let reader = Reader(child.output)
  let deadline = child.started + UInt64(timeout * 1e6)
  var outcome: Record?
  let noWindows = request["no_windows"] as? Bool ?? false
  var timedOut = false, stopped = false, intruded = false
  var firstFrame: UInt64?, lastFrame: UInt64 = 0, frames: Int32 = 0
  var lastWindows: [Record]?, hungStacks: [Record]?
  var firstWindow: (UInt64, Window)?, pictureOutcome = "not asked", images: [String] = []
  var imagesDue: UInt64 = 0, pictureDue: UInt64 = 0, polls = 0

  func isTarget(_ process: Tracked) -> Bool {
    let line = process.arguments.joined(separator: " ")
    let first = (process.arguments.first ?? "").lowercased().replacingOccurrences(of: "\\", with: "/")
    return !early.contains(process.pid) && line.contains(marker) && first.hasSuffix(executable)
  }

  while outcome == nil {
    let turn = now()
    watcher.scan()
    polls += 1
    let own = watcher.tracked.values.filter { !early.contains($0.pid) && !isService($0) }
    if noWindows, !windows(of: Set(watcher.alive.map(\.pid))).isEmpty { (stopped, intruded) = (true, true) }
    if firstWindow == nil, let window = windows(of: Set(own.map(\.pid))).first {
      firstWindow = (now(), window)
      pictureDue = now() + UInt64((request["picture_after_ms"] as? Double ?? 200) * 1e6)
    }
    if let (_, window) = firstWindow, pictureDue != 0, now() >= pictureDue {
      pictureDue = 0
      if let file = request["picture"] as? String { pictureOutcome = picture(of: window.id, to: file) }
    }
    if request["images"] as? Bool == true, now() >= imagesDue, let target = own.first(where: { isTarget($0) && !$0.gone }) {
      let found = graphicsImages(of: target.pid)
      if found.count > images.count { images = found }
      imagesDue = now() + (images.isEmpty ? 100_000_000 : 700_000_000)
    }
    if let file = request["tap"] as? String, case let count = framesNoted(in: file), count != frames {
      frames = count
      lastFrame = now()
      if firstFrame == nil { firstFrame = lastFrame }
    }
    outcome = ended(child.pid)
    if outcome == nil, let limit = stopAfter, Double(now() - child.started) / 1e6 > limit { stopped = true }
    if outcome == nil, let limit = stopAfterFrame, let firstFrame, ms(firstFrame, now()) > limit { stopped = true }
    if outcome == nil, let limit = request["stop_after_first_window_ms"] as? Double, let shown = firstWindow?.0, ms(shown, now()) > limit { stopped = true }
    if outcome == nil, now() > deadline { timedOut = true }
    if outcome == nil, stopped || timedOut {
      lastWindows = windows(of: Set(own.map(\.pid))).map { ["width": $0.bounds.width, "height": $0.bounds.height] }
      // A hang can be looked into only while it lasts, so before anything is ended.
      let still = firstFrame != nil && ms(lastFrame, now()) > request["hung_after_still_ms"] as? Double ?? .infinity
      if let stem = request["stacks"] as? String, !intruded, timedOut || still { hungStacks = stacks(of: watcher.alive, to: stem) }
      for process in watcher.alive where intruded || (!early.contains(process.pid) && !isService(process)) { kill(process.pid, SIGKILL) }
      killpg(child.pid, SIGKILL)
      var status: Int32 = 0
      waitpid(child.pid, &status, 0)
      outcome = ["stopped_by_lab": true]
    }
    let spent = now() - turn
    if outcome == nil, spent < 10_000_000 { usleep(UInt32((10_000_000 - spent) / 1000)) }
  }
  let finished = now()
  // The program's output can arrive just after its launcher ends.
  while !reader.snapshot().ended, now() - finished < 500_000_000 { usleep(1000) }
  watcher.scan()
  let lines = reader.snapshot().lines
  // A launcher may return a moment before the program is gone, not longer.
  while watcher.alive.contains(where: isTarget), now() - finished < 1_000_000_000 {
    usleep(5000)
    watcher.scan()
  }

  var left: [String] = []
  for process in watcher.alive where isTarget(process) {
    left.append(process.arguments.joined(separator: " "))
    kill(process.pid, SIGKILL)
  }
  let targets = watcher.tracked.values.filter(isTarget)
  let own = watcher.tracked.values.filter { !early.contains($0.pid) && !isService($0) }
  let services = watcher.tracked.values.filter { early.contains($0.pid) || isService($0) }
  let programCPU = own.reduce(UInt64(0)) { $0 + $1.last.cpu }
  let servicesAfter = services.reduce(UInt64(0)) { $0 + $1.last.cpu }
  let serviceCPU = servicesAfter - min(servicesBefore, servicesAfter)
  let foreign = loadTrail.foreignCores(since: child.started, own: Double(programCPU + serviceCPU) / 1e9)

  var answer: Record = [
    "launched": true, "wall_ms": ms(child.started, finished), "timed_out": timedOut, "stopped": stopped, "opened_a_window": intruded,
    "started_unix": Date().timeIntervalSince1970 - ms(child.started, now()) / 1000,
    "lines": lines.map { [ms(child.started, $0.0), $0.1] as [Any] },
    "program_cpu_ms": Double(programCPU) / 1e6,
    "target_cpu_ms": Double(targets.reduce(UInt64(0)) { $0 + $1.last.cpu }) / 1e6,
    "service_cpu_ms": Double(serviceCPU) / 1e6,
    "peak_memory_mib": Double(targets.map(\.peak).max() ?? 0) / 1_048_576,
    "target_seen": !targets.isEmpty, "target_pids": targets.map { Int($0.pid) },
    "translated": targets.contains(where: \.translated),
    "processes": watcher.tracked.values.sorted { $0.pid < $1.pid }.map {
      ["pid": Int($0.pid), "command": String($0.arguments.joined(separator: " ").prefix(300)), "new": !early.contains($0.pid),
        "service": isService($0), "translated": $0.translated, "cpu_ms": Double($0.last.cpu) / 1e6, "peak_mib": Double($0.peak) / 1_048_576] as Record
    },
    "left_running": left, "images": images, "picture": pictureOutcome, "poll_ms": ms(child.started, finished) / Double(max(polls, 1)),
    "foreign_cores": foreign, "machine_before": before, "machine_after": machine(),
  ]
  if let outcome { answer.merge(outcome) { $1 } }
  if let firstFrame {
    answer["first_frame_ms"] = ms(child.started, firstFrame)
    answer["still_for_ms"] = ms(lastFrame, finished)
  }
  if let (time, window) = firstWindow {
    answer["first_window_ms"] = ms(child.started, time)
    answer["window"] = ["width": window.bounds.width, "height": window.bounds.height]
  }
  if let lastWindows { answer["windows_when_stopped"] = lastWindows }
  if let hungStacks { answer["stacks"] = hungStacks }
  return answer
}

/// What every thread of these processes is doing, by macOS's own `sample`, each in a
/// file of its own beside `stem`. All at once, so that they show the same moment; it
/// stops a process only for an instant at a time. Returns what came of each.
func stacks(of processes: [Tracked], to stem: String) -> [Record] {
  let started = processes.map { process -> (Tracked, String, Process?) in
    let file = "\(stem).\(process.pid).sample.txt"
    let sampler = Process()
    sampler.executableURL = URL(fileURLWithPath: "/usr/bin/sample")
    sampler.arguments = ["\(process.pid)", "2", "-file", file]
    sampler.standardOutput = FileHandle.nullDevice
    sampler.standardError = FileHandle.nullDevice
    return (process, file, (try? sampler.run()) == nil ? nil : sampler)
  }
  let limit = now() + 40_000_000_000
  return started.map { process, file, sampler in
    while let sampler, sampler.isRunning, now() < limit { usleep(50_000) }
    if let sampler, sampler.isRunning { sampler.terminate() }
    let text = (try? String(contentsOfFile: file, encoding: .utf8)) ?? ""
    return ["pid": Int(process.pid), "command": String(process.arguments.joined(separator: " ").prefix(200)), "file": (file as NSString).lastPathComponent,
      "threads": text.components(separatedBy: "\n").filter { $0.hasPrefix("    ") && $0.contains(" Thread_") }.count]
  }
}

// MARK: - Sessions: one runner's services, kept up between its programs

final class Holder {
  let child: Child
  let watcher: Watcher
  let reader: Reader
  init(child: Child, watcher: Watcher) {
    (self.child, self.watcher) = (child, watcher)
    reader = Reader(child.output)
  }
}
var holder: Holder?

func startHolder(_ request: Record) -> Record {
  let watcher = Watcher(root: request["root"] as! String, prefix: Prefix(request["prefix"] as! String))
  let before = watcher.clear(within: 15)
  do {
    let child = try spawn(request, errors: request["stderr"] as! String)
    watcher.launcher = child.pid
    let started = Holder(child: child, watcher: watcher)
    holder = started
    while true {
      started.watcher.scan()
      if let line = started.reader.snapshot().lines.first(where: { $0.1.contains("@lab ready") }) {
        return ["ok": true, "ready_ms": ms(child.started, line.0), "stopped_before": before]
      }
      if request["no_windows"] as? Bool == true, !windows(of: Set(started.watcher.alive.map(\.pid))).isEmpty {
        for process in started.watcher.alive { kill(process.pid, SIGKILL) }
        return ["ok": false, "error": "it opened a window, so it was ended", "stopped": stopHolder()]
      }
      if let outcome = ended(child.pid) {
        holder = nil
        return ["ok": false, "error": "ended early: \(outcome)", "output": started.reader.snapshot().lines.map(\.1)]
      }
      if ms(child.started, now()) > request["timeout_ms"] as? Double ?? 60000 {
        let stopped = stopHolder()
        return ["ok": false, "error": "never got ready", "stopped": stopped]
      }
      usleep(2000)
    }
  } catch { return ["ok": false, "error": error.localizedDescription] }
}

/// Lets the runner's services end by themselves, then stops what is left of
/// the processes seen since the holder started.
func stopHolder() -> Record {
  guard let current = holder else { return ["ok": true] }
  holder = nil
  current.watcher.scan()
  close(current.child.input)
  current.watcher.reaps = true
  let start = now()
  let left = current.watcher.clear(within: 15)
  return ["ok": true, "closed_ms": ms(start, now()), "stopped": left]
}

// MARK: - The conversation

signal(SIGPIPE, SIG_IGN)
guard CommandLine.arguments.count == 2 else {
  fputs("usage: labagent <socket>\n", stderr)
  exit(2)
}
let connection = socket(AF_UNIX, SOCK_STREAM, 0)
var address = sockaddr_un()
address.sun_family = sa_family_t(AF_UNIX)
withUnsafeMutableBytes(of: &address.sun_path) { CommandLine.arguments[1].utf8CString.withUnsafeBytes($0.copyMemory) }
let connected = withUnsafePointer(to: &address) {
  $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { connect(connection, $0, socklen_t(MemoryLayout<sockaddr_un>.size)) }
}
guard connected == 0 else {
  perror("labagent: connect")
  exit(1)
}
_ = fcntl(connection, F_SETFD, FD_CLOEXEC)
pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0)
let conversation = fdopen(connection, "r")!
var line: UnsafeMutablePointer<CChar>?
var capacity = 0
while getline(&line, &capacity, conversation) > 0 {
  guard let text = line, let request = try? JSONSerialization.jsonObject(with: Data(String(cString: text).utf8)) as? Record else { continue }
  var answer: Record
  switch request["do"] as? String {
  case "machine":
    answer = machine()
    if request["timers"] as? Bool == true { answer["timer_control"] = timerControl() }
  case "clear":
    let watcher = Watcher(root: request["root"] as! String, prefix: Prefix(request["prefix"] as! String))
    answer = ["stopped": watcher.clear(within: request["within_s"] as? Double ?? 15)]
  case "hold": answer = startHolder(request)
  case "release": answer = stopHolder()
  case "run": answer = run(request)
  default: answer = ["error": "unknown request"]
  }
  var data = try! JSONSerialization.data(withJSONObject: answer)
  data.append(10)
  data.withUnsafeBytes { bytes in
    var sent = 0
    while sent < bytes.count {
      let count = write(connection, bytes.baseAddress! + sent, bytes.count - sent)
      if count <= 0 { break }
      sent += count
    }
  }
}
_ = stopHolder()
