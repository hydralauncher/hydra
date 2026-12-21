// A cartridge cut from its own scan. Used when no modelled shell matches: the
// Famicom, the rounded Super Famicom and PAL Super Nintendo shell, see-through
// Game Boy Color shells and odd one-offs.
import { T, pi, group, plate, plastic, print } from "../kit.js";

/** outline: [[x, y], …] in millimetres, centred on the cartridge. */
export default function tracedCart({ outline, width, height, depth, shell }) {
  const pak = group(null, "Game Pak"),
    tone = (k) => new T.Color(shell).multiplyScalar(k),
    shape = new T.Shape(outline.map(([x, y]) => new T.Vector2(x, y))),
    half = depth / 2;
  const resin = plastic("Shell", 0.5, tone(1)),
    seam = plastic("Joint", 0.65, tone(0.5));
  for (const s of [-1, 1])
    plate(
      pak,
      resin,
      0,
      0,
      s > 0 ? 0.35 : -half + 0.5,
      shape,
      half - 0.85,
      0.45
    );
  const waist = plate(pak, seam, 0, 0, -0.4, shape, 0.8, 0.02);
  waist.scale.set(0.985, 0.985, 1);
  print(pak, "cart", width, height, 0, 0, half + 0.03, 0, {
    finish: "label",
    shape,
  });
  const k = Math.min(width, height);
  plate(
    pak,
    seam,
    0,
    0,
    -half - 0.02,
    new T.Shape(
      [
        [-0.3, -0.2],
        [0.3, -0.2],
        [0.3, 0.2],
        [-0.3, 0.2],
      ].map(([x, y]) => new T.Vector2(x * k, y * k))
    ),
    0.05,
    0.02
  ).rotation.y = 0;
  pak.userData.traced = true;
  return { root: pak, size: [width, height, depth] };
}
