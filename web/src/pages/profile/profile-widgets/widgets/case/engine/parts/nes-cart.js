// NES Game Pak, North American and European shell. Geometry by Astra (nes-case).
import {
  T,
  pi,
  group,
  mesh,
  box,
  plate,
  rect,
  plastic,
  print,
  projectGrain,
} from "../kit.js";

export default function nesCart({ shell = 0x949392 }) {
  const pak = group(null, "Game Pak");
  // Every plastic follows the color sampled from the cartridge scan.
  const tone = (k) => new T.Color(shell).multiplyScalar(k);
  const trim = plastic("Screw well", 0.36, 0x101114);
  const resin = plastic("Textured ABS", 0.54, tone(1), 0.24),
    lip = plastic("Molded ribs", 0.47, tone(0.97)),
    groove = plastic("Seam", 0.65, tone(0.47)),
    steel = plastic("Slotted screws", 0.31, 0x918a7f);
  steel.metalness = 0.74;
  const pcb = plastic("Edge board", 0.48, 0x355744),
    gold = plastic("Contact fingers", 0.31, 0xd7ae5e);
  gold.metalness = 0.69;
  const body = rect(119.45, 109, 0.93);
  plate(pak, groove, 0, 12, -0.33, body, 0.66);
  for (let sign of [-1, 1]) {
    const half = group(pak, sign === 1 ? "Front shell" : "Rear shell");
    half.scale.z = sign;
    plate(half, resin, 0, 12, 0.25, rect(119.7, 109.6, 0.72), 5.48, 0.13);
    box(half, resin, 0, -54.4, 4.87, 105.6, 25.15, 1.98, 0.39);
    for (let k of [-1, 1])
      box(half, lip, k * 51.92, -54.1, 2.52, 1.92, 25.33, 4.93, 0.29);
    // Lower shoulders frame the recessed connector.

    box(half, resin, -50.62, 12.05, 7.04, 18.65, 109.76, 2.82, 0.38);
    box(half, resin, 22.37, 12.06, 7.04, 75.2, 109.76, 2.82, 0.38);
    box(half, resin, -46.97, -54.49, 7.04, 11.67, 24.88, 2.82, 0.35);
    box(half, resin, 18.82, -54.49, 7.04, 67.99, 24.88, 2.82, 0.35);
    if (sign < 0)
      box(half, resin, -28.18, -8.51, 7.04, 26.65, 116.75, 2.82, 0.22);
    for (let j = 0; j < (sign > 0 ? 47 : 7); j++) {
      let y = 65.62 - 2.51 * j,
        depth = j < 7 ? 1.09 : 2.48;
      box(half, lip, -28.16, y, 5.75 + depth / 2, 25.85, 2.34, depth, 0.18);
    }
    if (sign > 0) box(half, lip, -28.16, -60.25, 7, 25.86, 12.89, 2.69, 0.55);
  }
  const arrow = new T.Shape();
  arrow.moveTo(-5, -32);
  arrow.lineTo(0, -40.6);
  arrow.lineTo(5, -32);
  arrow.closePath();
  plate(pak, lip, 0, 0, 8.48, arrow, 0.18, 0.09);
  print(pak, "label", 55.53, 90.88, 15.94, 21.5, 8.53, 0, {
    finish: "label",
    shape: rect(55.53, 90.88, 1.05),
  });
  print(pak, "labelTop", 55.6, 12.5, 15.94, 67.05, 0.05, 0, {
    finish: "label",
  }).rotation.x = -pi / 2;
  print(pak, "nesCaution", 81.6, 31.7, 0, -14.5, -8.55, pi, {
    finish: "label",
    shape: rect(81.6, 31.7, 0.9),
  });
  print(pak, "nesPatent", 49.8, 14.4, 0, -48.8, -8.57, pi, {
    finish: "label",
    shape: rect(49.8, 14.4, 0.58),
  });
  for (let sign of [-1, 1])
    box(pak, groove, sign * 51.75, -66.77, 0, 1.98, 0.25, 0.5);
  for (let [x, y] of [
    [0, 8],
    [-54, 59],
    [54, 59],
    [-54, -34],
    [54, -34],
  ]) {
    for (let [mat, r, z] of [
      [groove, 2.94, -8.52],
      [trim, 2.38, -8.65],
      [steel, 1.76, -8.75],
    ])
      mesh(
        pak,
        new T.CylinderGeometry(r, r, 0.16, 32),
        mat,
        x,
        y,
        z
      ).rotation.x = pi / 2;
    box(pak, groove, x, y, -8.85, 3.35, 0.46, 0.085).rotation.z =
      x * 0.12 + y * 0.2;
  }
  box(pak, pcb, 0, -53.43, 0, 100, 21.92, 1.47);
  for (let sign of [-1, 1])
    for (let i = 0; i < 36; i++)
      box(
        pak,
        gold,
        (i - 17.5) * 2.5,
        -59.46,
        sign * 0.77,
        1.73,
        9.52,
        0.083,
        0.037
      );

  projectGrain(pak, (m) => m.normalMap);
  return { root: pak, size: [120, 134, 17.6] };
}
