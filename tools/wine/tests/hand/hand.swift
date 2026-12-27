// hand: looks at one window and uses mouse and keyboard for our own test runs. Clicks and keys go only to the named
// program: it must be in front, otherwise nothing is sent.
//   hand list | shot <window id> <file.png> | front <pid>
//   hand click <pid> <window id> <x 0..1> <y 0..1> [right|double] | move <pid> <dx> <dy> [steps]
//   hand key <pid> <key code> [milliseconds] [cmd]
import AppKit
let a = CommandLine.arguments
func fail(_ s: String) -> Never { print("hand: " + s); exit(1) }
func windows() -> [[String: Any]] {
    (CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? [])
        .filter { ($0["kCGWindowLayer"] as? Int ?? 1) == 0 }
}
func bounds(_ w: [String: Any]) -> CGRect { CGRect(dictionaryRepresentation: w["kCGWindowBounds"] as! CFDictionary) ?? .zero }
func needFront(_ pid: pid_t) {
    let app = NSRunningApplication(processIdentifier: pid)
    if NSWorkspace.shared.frontmostApplication?.processIdentifier != pid { app?.activate(options: []); usleep(500_000) }
    RunLoop.current.run(until: Date().addingTimeInterval(0.1))
    guard let top = windows().first, top["kCGWindowOwnerPID"] as? pid_t == pid else { fail("that program is not in front, nothing sent") }
}
let source = CGEventSource(stateID: .hidSystemState)
guard a.count > 1 else { fail("which command?") }
switch a[1] {
case "list":
    for w in windows() { let b = bounds(w)
        print(w["kCGWindowNumber"]!, w["kCGWindowOwnerPID"]!, w["kCGWindowOwnerName"] ?? "", "\(Int(b.minX)),\(Int(b.minY)) \(Int(b.width))x\(Int(b.height))") }
case "shot":
    let p = Process(); p.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture"); p.arguments = ["-x", "-o", "-l", a[2], a[3]]
    try! p.run(); p.waitUntilExit(); exit(p.terminationStatus)
case "front": needFront(pid_t(a[2])!)
case "click":
    let pid = pid_t(a[2])!; needFront(pid)
    guard let w = windows().first(where: { "\($0["kCGWindowNumber"]!)" == a[3] }), w["kCGWindowOwnerPID"] as? pid_t == pid else { fail("no such window of that program") }
    let b = bounds(w), at = CGPoint(x: b.minX + b.width * Double(a[4])!, y: b.minY + b.height * Double(a[5])!)
    guard b.contains(at) else { fail("outside the window") }
    let how = a.count > 6 ? a[6] : "", right = how == "right"
    CGEvent(mouseEventSource: source, mouseType: .mouseMoved, mouseCursorPosition: at, mouseButton: .left)!.post(tap: .cghidEventTap); usleep(150_000)
    for n in 1...(how == "double" ? 2 : 1) {
        for t in right ? [CGEventType.rightMouseDown, .rightMouseUp] : [.leftMouseDown, .leftMouseUp] {
            let e = CGEvent(mouseEventSource: source, mouseType: t, mouseCursorPosition: at, mouseButton: right ? .right : .left)!
            e.setIntegerValueField(.mouseEventClickState, value: Int64(n)); e.post(tap: .cghidEventTap); usleep(80_000) } }
case "move":
    needFront(pid_t(a[2])!); let n = a.count > 5 ? Int(a[5])! : 20
    for _ in 0..<n { let at = CGEvent(source: nil)!.location
        let e = CGEvent(mouseEventSource: source, mouseType: .mouseMoved, mouseCursorPosition: at, mouseButton: .left)!
        e.setIntegerValueField(.mouseEventDeltaX, value: Int64(a[3])! / Int64(n)); e.setIntegerValueField(.mouseEventDeltaY, value: Int64(a[4])! / Int64(n))
        e.post(tap: .cghidEventTap); usleep(16_000) }
case "key":
    needFront(pid_t(a[2])!); let k = CGKeyCode(a[3])!
    let down = CGEvent(keyboardEventSource: source, virtualKey: k, keyDown: true)!
    if a.count > 5 && a[5] == "cmd" { down.flags = .maskCommand }
    down.post(tap: .cghidEventTap)
    usleep(UInt32(a.count > 4 ? Int(a[4])! : 90) * 1000)
    CGEvent(keyboardEventSource: source, virtualKey: k, keyDown: false)!.post(tap: .cghidEventTap)
default: fail("unknown command")
}
