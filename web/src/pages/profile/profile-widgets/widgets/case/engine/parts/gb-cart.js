// Game Boy Game Pak, also used by dual-mode Game Boy Color games.
// Geometry by Astra (gb-case).
import {
  T,
  pi,
  group,
  mesh,
  box,
  plate,
  rect,
  plastic,
  disk,
  word,
  print,
  projectGrain,
} from "../kit.js";

export default function gbCart({ shell = 0x9b9a9c }) {
  const pak = group(null, "Game Pak");
  // Every plastic follows the color sampled from the cartridge scan.
  const tone = (k) => new T.Color(shell).multiplyScalar(k);
  const circuit = plastic("Solder mask", 0.51, 0x18573f),
    graphite = plastic("Graphite", 0.46, 0x242631),
    nickel = plastic("Screw heads", 0.26, 0xc7c5b7),
    gold = plastic("Contacts", 0.25, 0xe3b958);
  nickel.metalness = 0.73;
  gold.metalness = 0.68;
  // Original Game Boy shell, with power-switch clearance at the top right.
  const resin = plastic("Textured ABS", 0.51, tone(1), 0.23);
  const edge = plastic("Smooth ribs", 0.36, tone(0.98));
  const low = plastic("Recess", 0.54, tone(0.86), 0.18);
  const type = plastic("Raised resin", 0.32, tone(1.04));
  const seam = plastic("Shell joint", 0.58, tone(0.66));
  function outline(bottom) {
    const shape = new T.Shape();
    shape.moveTo(-28.45, bottom);
    shape.lineTo(-28.45, 31.65);
    shape.quadraticCurveTo(-28.45, 32.36, -27.65, 32.36);
    shape.lineTo(22.53, 32.36);
    shape.quadraticCurveTo(23.37, 32.36, 23.37, 31.61);
    shape.lineTo(23.37, 29.31);
    shape.lineTo(27.7, 29.31);
    shape.quadraticCurveTo(28.45, 29.31, 28.45, 28.53);
    shape.lineTo(28.45, bottom);
    shape.closePath();
    return shape;
  }
  plate(pak, seam, 0, 0, -0.22, outline(-23), 0.37, 0.05);
  plate(pak, resin, 0, 0, -2.76, outline(-22.85), 2.44, 0.14);
  plate(pak, resin, 0, 0, 0.27, outline(-22.85), 2.23, 0.12);
  plate(pak, resin, 0, 0, -3.82, outline(-32.35), 1.04, 0.15);
  const front = outline(-32.35);
  front.holes.push(
    rect(42.97, 38.17, 1.41, 0, -4.76),
    rect(46.46, 12.12, 6.04, 0, 21.82)
  );
  plate(pak, resin, 0, 0, 2.59, front, 1.12, 0.15);
  plate(pak, low, 0, 21.82, 2.56, rect(46.45, 12.1, 6.04), 0.24);
  plate(pak, edge, 0, 21.82, 2.81, rect(45.65, 11.44, 5.7), 0.12);
  function italic(m) {
    if (!m) return;
    m.geometry.applyMatrix4(new T.Matrix4().makeShear(0, 0, -0.21, 0, 0, 0));
  }
  italic(word(pak, type, "Nintendo", -10.14, 21.42, 3.24, 14.31, 2.85, 0.56));
  italic(word(pak, type, "GAME BOY", 7.91, 21.84, 3.24, 18.85, 3.67, 0.56));
  for (let sign of [-1, 1]) {
    for (let i = 0; i < 5; i++) {
      const y = 17.72 + i * 2.08,
        w = 5.1 + Math.pow(i - 2, 2) * 0.28;
      box(pak, low, sign * (28.44 - w / 2), y, 3.87, w, 0.38, 0.07, 0.03);
      box(
        pak,
        edge,
        sign * (28.44 - w / 2),
        y + 0.52,
        3.95,
        w,
        0.82,
        0.22,
        0.1
      );
    }
    box(pak, edge, 27.68 * sign, -27.28, 0, 1.62, 10.2, 6.55, 0.25);
    box(pak, seam, sign * 27.23, -13.6, 3.88, 0.26, 37.4, 0.08, 0.04);
    box(pak, edge, sign * 27.9, -13.6, 3.97, 0.94, 37.4, 0.29, 0.12);
  }
  plate(pak, low, 0, -4.76, 2.54, rect(42.92, 38.12, 1.41), 0.58, 0.08);
  print(pak, "label", 42.14, 36.89, 0, -4.76, 3.29, 0, {
    finish: "label",
    shape: rect(42.14, 36.89, 1.22),
  });
  const arrow = new T.Shape(
    [
      [-3, -26.4],
      [3, -26.4],
      [0, -30.14],
    ].map((v) => new T.Vector2(...v))
  );
  plate(pak, edge, 0, 0, 3.88, arrow, 0.18, 0.07);
  const rear = group(pak, "Rear shell");
  rear.rotation.y = pi;
  box(rear, low, 0, 27.93, 3.96, 21.26, 4.27, 0.1);
  word(rear, type, "M A D E  I N  J A P A N", 0, 28, 4.09, 19.15, 1.86, 0.2);
  word(rear, type, "PAT. PEND.", 0, 23.95, 4.11, 12.2, 1.59, 0.16);
  box(rear, low, 0, -22.79, 4, 56.2, 0.34, 0.1);
  for (let sign of [-1, 1])
    box(rear, edge, sign * 24.4, -0.14, 3.99, 0.26, 44.78, 0.09);
  disk(rear, low, 0, -0.35, 3.99, 1.84, 0.13);
  disk(rear, edge, 0, -0.35, 4.06, 1.19, 0.07);
  disk(rear, seam, 0, -15.86, 3.99, 2.68, 0.16);
  disk(rear, graphite, 0, -15.86, 4.08, 2.14, 0.11);
  disk(rear, nickel, 0, -15.86, 4.16, 1.61, 0.14);
  for (let i = 0; i < 6; i++)
    box(
      rear,
      nickel,
      1.55 * Math.cos((i * pi) / 3),
      -15.86 + 1.55 * Math.sin((i * pi) / 3),
      4.17,
      0.52,
      0.48,
      0.15,
      0.058
    ).rotation.z = (i * pi) / 3;
  disk(rear, graphite, 0, -15.86, 4.24, 0.53, 0.06);
  box(pak, circuit, 0, -26.64, -1.08, 51.58, 10.16, 1.03);
  for (let i = 0; i < 32; i++)
    box(pak, gold, (i - 15.5) * 1.5, -28.61, -0.536, 1.12, 5.75, 0.084, 0.03);

  projectGrain(pak, (m) => m.normalMap);
  return { root: pak, size: [57, 65, 8.4] };
}
