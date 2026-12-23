// Folding carton for every boxed Nintendo game. One net, any size.
// The net, tuck and dust flaps follow Astra's cartons (nes, snes, n64, gb, gbc,
// gba). Changed here: width, height, depth and the opening end are parameters,
// and the inside is grey board, as on a flattened Nintendo 64 carton.
import {
  T,
  pi,
  group,
  box,
  plate,
  paperboard,
  plastic,
  print,
  projectGrain,
} from "../kit.js";

/** opening: "top" (NES, Game Boy family) or "side" (Super Nintendo, N64). */
export default function carton({ name, w, h, d, opening }) {
  const root = group(null, name),
    body = group(root, "Printed carton"),
    side = opening === "side",
    // The net is modelled opening upwards, then turned for side openings.
    net = group(body, "Net"),
    W = side ? h : w,
    H = side ? w : h,
    board = paperboard(0xd2cfc8),
    ivory = plastic("Folded tray", 0.85, 0xe6e3da),
    slot = plastic("Tray well", 0.9, 0x8d887d),
    t = 0.5;
  net.rotation.z = side ? -pi / 2 : 0;
  box(net, board, 0, 0, d / 2 - t / 2, W, H, t, 0.12);
  box(net, board, 0, 0, -d / 2 + t / 2, W, H, t, 0.12);
  for (const s of [-1, 1])
    box(net, board, s * (W / 2 - t / 2), 0, 0, t, H, d - 0.1, 0.12);
  box(net, board, 0, -H / 2 + t / 2, 0, W, t, d - 0.1, 0.12);
  // White tray, set back from the opening, with the well the Game Pak sat in.
  box(net, ivory, 0, -3.5, 0, W - 3, H - 9, d - 3, 0.4);
  box(net, slot, 0, H / 2 - 8, 0, W * 0.72, 0.5, d * 0.62, 0.2);

  const out = 0.06;
  const card = (face, more) => ({
    finish: "card",
    tag: { face, side },
    ...more,
  });
  print(body, "front", w, h, 0, 0, d / 2 + out, 0, card("front"));
  print(body, "back", w, h, 0, 0, -d / 2 - out, pi, card("back"));
  print(body, "spine", d, h, -w / 2 - out, 0, 0, -pi / 2, card("left"));
  const lying = (parent, y, up, width) => {
    const a = print(
      parent,
      "spine",
      width,
      d,
      0,
      y,
      0,
      0,
      card(up ? "top" : "bottom", { turnBy: 1 })
    );
    a.rotation.x = up ? -pi / 2 : pi / 2;
    return a;
  };
  if (side) lying(body, h / 2 + out, true, w);
  else print(body, "spine", d, h, w / 2 + out, 0, 0, pi / 2, card("right"));
  lying(body, -h / 2 - out, false, w);

  const flap = group(net, "End flap", 0, H / 2, -d / 2);
  box(flap, board, 0, -t / 2, d / 2, W - 0.4, t, d - 0.3, 0.14);
  lying(flap, out, true, W).position.z = d / 2;
  const tuck = group(flap, "Tuck tab", 0, -t / 2, d - 0.5),
    tongue = new T.Shape(),
    b = W / 2 - 2.2;
  tongue.moveTo(-b, 0);
  tongue.lineTo(-b, 10);
  tongue.quadraticCurveTo(-b, 15, -b + 5, 15);
  tongue.lineTo(b - 5, 15);
  tongue.quadraticCurveTo(b, 15, b, 10);
  tongue.lineTo(b, 0);
  tongue.closePath();
  plate(tuck, board, 0, 0.15, 0, tongue, 0.32, 0.06).rotation.x = pi / 2;
  const wings = [-1, 1].map((s) => {
    const wing = group(net, "Dust flap", s * (W / 2 - t), H / 2 - 0.5, 0),
      k = d / 2 - 0.6,
      f = new T.Shape(
        [
          [0, -k],
          [0, k],
          [14, k],
          [24, k * 0.55],
          [24, -k * 0.7],
          [21, -k],
        ].map((v) => new T.Vector2(v[0] * -s, v[1]))
      );
    plate(wing, board, 0, 0, 0, f, 0.36, 0.045).rotation.x = pi / 2;
    return wing;
  });
  for (const g of [flap, tuck, ...wings]) g.userData.moves = true;
  projectGrain(net, (m) => m === board, 72);

  /** 0 is a closed box, 1 is a lifted flap. */
  const open = (k) => {
    flap.rotation.x = (-112 * pi * k) / 180;
    tuck.rotation.x = (pi / 2) * (1 - 0.8 * k);
    wings.forEach((wing, i) => (wing.rotation.z = (i ? -1 : 1) * 1.15 * k));
  };
  open(0);
  return { kind: "carton", root, body, open, opening, size: [w, h, d] };
}
