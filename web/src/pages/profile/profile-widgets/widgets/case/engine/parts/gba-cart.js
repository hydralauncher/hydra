// Game Boy Advance Game Pak. Geometry by Astra (gba-case). The shell was a
// red translucent resin for FireRed; here it takes any sampled color.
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

export default function gbaCart({ shell = 0x3a3a40 }) {
  const pak = group(null, "Game Pak");
  // Every plastic follows the color sampled from the cartridge scan.
  const tone = (k) => new T.Color(shell).multiplyScalar(k);
  const ruby = plastic("Shell", 0.42, tone(1), 0.12),
    rail = plastic("Edges", 0.36, tone(0.86)),
    highlight = plastic("Raised lettering", 0.33, tone(1.12)),
    shadow = plastic("Inset shadow", 0.52, tone(0.5)),
    circuit = plastic("Solder mask", 0.51, 0x18573f),
    graphite = plastic("Graphite", 0.46, 0x242631),
    nickel = plastic("Screw heads", 0.26, 0xc7c5b7),
    gold = plastic("Contacts", 0.25, 0xe3b958);
  nickel.metalness = 0.73;
  gold.metalness = 0.68;
  function screw(p, x, y, z) {
    const s = group(p, "Tri-wing screw", x, y, z);
    disk(s, graphite, 0, 0, 0, 1.92, 0.17);
    disk(s, nickel, 0, 0, 0.1, 1.51, 0.19);
    for (let i = 0; i < 3; i++) {
      let a = (i * 2 * pi) / 3;
      box(
        s,
        graphite,
        0.49 * Math.cos(a),
        0.49 * Math.sin(a),
        0.215,
        1.17,
        0.35,
        0.08,
        0.04
      ).rotation.z = a + 0.2;
    }
  }
  // AGB cartridge. The lower edge remains open around the circuit board.
  const electronics = group(pak, "Cartridge PCB");
  box(electronics, circuit, 0, -1.45, -1.17, 52.7, 30.7, 0.86, 0.27);
  for (let i = 0; i < 32; i++)
    box(
      electronics,
      gold,
      (i - 15.5) * 1.5,
      -13.51,
      -0.703,
      1.08,
      6.42,
      0.09,
      0.04
    );
  const rear = group(pak, "Rear face");
  rear.rotation.y = pi;
  box(rear, ruby, 0, -0.14, 3.54, 56.9, 33.4, 1.01, 0.44).renderOrder = 3;
  for (let s of [-1, 1]) {
    box(pak, rail, s * 27.89, -0.22, 0.04, 1.35, 33.7, 7.46, 0.38);
    box(pak, ruby, s * 26.53, -0.42, -0.08, 1.2, 32.96, 6.14, 0.28);
    box(pak, ruby, s * 24.74, 2.25, 0.25, 1.13, 22, 6.73, 0.34);
    box(rear, rail, s * 25.55, -4.24, 3.96, 1.12, 23.88, 0.45);
    box(rear, shadow, s * 27.98, -0.38, 4.06, 0.21, 30.15, 0.095);
  }
  box(pak, ruby, 0, 14.01, 0, 59.86, 6.42, 8.08, 0.91);
  box(pak, rail, 0, 16.98, 0, 58.74, 0.51, 7.42, 0.23);
  box(pak, rail, 0, -16.88, 3.22, 55.8, 0.58, 1.22);
  box(pak, ruby, 0, -0.65, 3.13, 56.72, 32.66, 1.27, 0.39).renderOrder = 3;
  const facePlate = rect(56.3, 32.45, 0.64);
  facePlate.holes.push(rect(44.43, 22.94, 1.18, 0, -1.88));
  plate(pak, ruby, 0, -0.1, 3.69, facePlate, 0.36, 0.065).renderOrder = 4;
  const recess = rect(44.42, 22.92, 1.19);
  recess.holes.push(rect(43.93, 22.48, 1));
  plate(pak, shadow, 0, -1.98, 3.85, recess, 0.08, 0.03);
  print(pak, "label", 43.84, 22.38, 0, -1.98, 3.998, 0, {
    finish: "label",
    shape: rect(43.84, 22.38, 1.04),
  });
  let arch = new T.Shape();
  arch.moveTo(-22, 11.7);
  arch.quadraticCurveTo(0, 20.7, 22, 11.7);
  arch.quadraticCurveTo(0, 17.65, -22, 11.7);
  plate(pak, rail, 0, 0, 4.07, arch, 0.19, 0.04);
  word(pak, highlight, "GAME BOY ADVANCE", 0, 11.92, 4.25, 27.8, 2.31, 0.27);
  let arrow = new T.Shape(
    [
      [-5.25, 0.9],
      [0, -0.87],
      [5.25, 0.9],
    ].map((v) => new T.Vector2(...v))
  );
  plate(pak, rail, 0, -15.04, 4.11, arrow, 0.04, 0.028);
  const ring = rect(19.2, 4.56, 2.25);
  ring.holes.push(rect(18.61, 3.94, 1.95));
  plate(rear, rail, 0, 11.85, 4.08, ring, 0.07, 0.02);
  word(rear, rail, "Nintendo", 0, 11.85, 4.18, 15.92, 2.95);
  word(rear, rail, "MODEL NO. AGB-002", 0, 6.75, 4.17, 24.6, 1.97);
  word(rear, rail, "PAT. PEND. MADE IN JAPAN", 0, 3.55, 4.17, 31.8, 1.86);
  disk(rear, rail, 0, -8.8, 4.13, 3.27, 0.14);
  screw(rear, 0, -8.8, 4.23);
  for (let s of [-1, 1]) disk(rear, rail, 22.65 * s, -12, 4.11, 1.52, 0.16);

  const seam = plastic("Seam", 0.51, tone(0.55));
  for (let s of [-1, 1]) {
    box(pak, seam, s * 28.5, -3.15, -0.82, 0.12, 26, 0.21, 0.04);
    box(pak, rail, s * 26.22, -12.6, 0.02, 1.7, 8.52, 5.51, 0.19);
    box(pak, ruby, s * 27.34, 12.83, 1.64, 1.56, 6.73, 3.24, 0.3);
    for (let j = 0; j < 3; j++)
      box(pak, rail, s * 27.3, -13.7 + j * 0.6, 3.82, 1.1, 0.14, 0.18, 0.06);
  }

  projectGrain(pak, (m) => m.normalMap);
  return { root: pak, size: [58, 34.4, 8.9] };
}
