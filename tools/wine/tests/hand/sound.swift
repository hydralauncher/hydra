// sound <seconds> <file.caf>: records what the Mac plays, through ScreenCaptureKit; no microphone, no picture kept.
import ScreenCaptureKit
import AVFoundation
final class Out: NSObject, SCStreamOutput { var file: AVAudioFile?; var peak: Float = 0; var n = 0; let url: URL
  init(_ u: URL) { url = u }
  func stream(_ s: SCStream, didOutputSampleBuffer b: CMSampleBuffer, of t: SCStreamOutputType) {
    guard t == .audio, let d = b.formatDescription, var q = d.audioStreamBasicDescription, let f = AVAudioFormat(streamDescription: &q) else { return }
    try? b.withAudioBufferList { l, _ in
      guard let p = AVAudioPCMBuffer(pcmFormat: f, bufferListNoCopy: l.unsafePointer) else { return }
      if file == nil { file = try? AVAudioFile(forWriting: url, settings: f.settings, commonFormat: f.commonFormat, interleaved: f.isInterleaved) }
      try? file?.write(from: p); n += Int(p.frameLength)
      if let c = p.floatChannelData { for i in 0..<Int(p.frameLength) { peak = max(peak, abs(c[0][i])) } } } } }
let sec = Double(CommandLine.arguments[1])!, out = Out(URL(fileURLWithPath: CommandLine.arguments[2]))
let done = DispatchSemaphore(value: 0)
Task { do {
  let c = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
  let k = SCStreamConfiguration(); k.capturesAudio = true; k.sampleRate = 48000; k.channelCount = 2; k.width = 2; k.height = 2
  let s = SCStream(filter: SCContentFilter(display: c.displays[0], excludingWindows: []), configuration: k, delegate: nil)
  try s.addStreamOutput(out, type: .audio, sampleHandlerQueue: DispatchQueue(label: "a"))
  try await s.startCapture(); try await Task.sleep(nanoseconds: UInt64(sec * 1e9)); try await s.stopCapture()
  print("frames", out.n, "peak", out.peak) } catch { print("failed:", error) }; done.signal() }
done.wait()
