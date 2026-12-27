// Every window of this Mac that is large enough to ask something, for steam-play.sh: process, number, 1 if it is on screen.
// A window that is minimized or on another desktop is listed too, with 0. None of this needs the right to record the screen.
ObjC.import('CoreGraphics')
function run() {
  const all = ObjC.castRefToObject($.CGWindowListCopyWindowInfo(0, 0)), out = []
  for (let i = 0; i < all.count; i++) {
    const w = all.objectAtIndex(i), n = k => Number(ObjC.unwrap(w.objectForKey(k)) || 0), b = w.objectForKey('kCGWindowBounds')
    if (n('kCGWindowLayer') == 0 && n('kCGWindowAlpha') > 0 && Number(ObjC.unwrap(b.objectForKey('Width'))) >= 100 && Number(ObjC.unwrap(b.objectForKey('Height'))) >= 100)
      out.push([n('kCGWindowOwnerPID'), n('kCGWindowNumber'), n('kCGWindowIsOnscreen')].join(' '))
  }
  return out.join('\n')
}
