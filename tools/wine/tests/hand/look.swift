// look <dx> <dy> [steps]: moves the pointer itself in small steps, starting at the middle of the game window, and prints where it really is
import CoreGraphics
import Foundation
let a = CommandLine.arguments, n = a.count > 3 ? Int(a[3])! : 20
let src = CGEventSource(stateID: .hidSystemState)
var p = CGEvent(source: nil)!.location
print("from", p)
for _ in 0..<n {
    let dx = Double(a[1])! / Double(n), dy = Double(a[2])! / Double(n)
    p = CGEvent(source: nil)!.location
    let q = CGPoint(x: p.x + dx, y: p.y + dy)
    let e = CGEvent(mouseEventSource: src, mouseType: .mouseMoved, mouseCursorPosition: q, mouseButton: .left)!
    e.setIntegerValueField(.mouseEventDeltaX, value: Int64(dx)); e.setIntegerValueField(.mouseEventDeltaY, value: Int64(dy))
    e.post(tap: .cghidEventTap); usleep(16_000)
}
usleep(100_000); print("to", CGEvent(source: nil)!.location)
