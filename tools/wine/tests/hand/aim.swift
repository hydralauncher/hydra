// aim down | up | turn <dx> <dy> | fire [times]   (right button held between "down" and "up"); only when the given game is in front
import AppKit
let a = CommandLine.arguments, src = CGEventSource(stateID: .hidSystemState)
guard let f = NSWorkspace.shared.frontmostApplication, f.localizedName?.contains("RDR2") == true || ProcessInfo.processInfo.environment["PID"] == String(f.processIdentifier) else { print("game not in front"); exit(1) }
func post(_ t: CGEventType, _ b: CGMouseButton, _ dx: Double = 0, _ dy: Double = 0) {
    let p = CGEvent(source: nil)!.location
    let e = CGEvent(mouseEventSource: src, mouseType: t, mouseCursorPosition: CGPoint(x: p.x + dx, y: p.y + dy), mouseButton: b)!
    e.setIntegerValueField(.mouseEventDeltaX, value: Int64(dx)); e.setIntegerValueField(.mouseEventDeltaY, value: Int64(dy))
    e.setIntegerValueField(.mouseEventClickState, value: 1); e.post(tap: .cghidEventTap)
}
switch a[1] {
case "down": post(.rightMouseDown, .right)
case "up": post(.rightMouseUp, .right)
case "turn":
    let n = max(1, Int(max(abs(Double(a[2])!), abs(Double(a[3])!)) / 15))
    for _ in 0..<n { post(.rightMouseDragged, .right, Double(a[2])! / Double(n), Double(a[3])! / Double(n)); usleep(16_000) }
case "fire":
    for _ in 0..<(a.count > 2 ? Int(a[2])! : 1) { post(.leftMouseDown, .left); usleep(90_000); post(.leftMouseUp, .left); usleep(550_000) }
default: print("?")
}
