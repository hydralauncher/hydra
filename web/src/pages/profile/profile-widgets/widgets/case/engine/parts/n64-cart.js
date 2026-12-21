// Nintendo 64 Game Pak. Geometry by Astra (n64-case).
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

export default function n64Cart({ shell = 0x93969b }) {
  const pak = group(null, "Game Pak");
  // Every plastic follows the color sampled from the cartridge scan.
  const tone = (k) => new T.Color(shell).multiplyScalar(k);
  const resin = plastic("Pebbled grey ABS", 0.54, tone(1), 0.21);
  const lip = plastic("Satin mold edge", 0.37, tone(0.95));
  const groove = plastic("Joint", 0.7, tone(0.38));
  const steel = plastic("Gamebit fasteners", 0.26, 0xa1987e);
  steel.metalness = 0.79;
  const gold = plastic("Contact pads", 0.24, 0xc69b47);
  gold.metalness = 0.72;
  const pcb = plastic("Circuit board", 0.44, 0x28583c);
  const crown = (x) => 38.4 - 0.00322 * x * x;
  function arch(start, end, bottom = -38.3) {
    let s = new T.Shape();
    s.moveTo(start, bottom);
    s.lineTo(end, bottom);
    s.lineTo(end, crown(end));
    s.quadraticCurveTo(
      (start + end) / 2,
      38.4 - 0.00322 * start * end,
      start,
      crown(start)
    );
    s.closePath();
    return s;
  }
  // Split the casing into two arched halves with side channels and a recessed connector.
  for (let side of [-1, 1]) {
    const half = group(pak, side > 0 ? "Label half" : "Rear half");
    half.rotation.y = side > 0 ? 0 : pi;
    const body = arch(-57.35, 57.35, -28);
    plate(half, resin, 0, 0, 0.49, body, 6.85, 0.38);
    for (let sign of [-1, 1]) {
      box(half, lip, sign * 51, -33.1, 2.4, 12.85, 10.96, 4.55, 0.47);
    }
    box(half, resin, 0, -32.84, 5.83, 114.96, 11.44, 3.04, 0.34);
    const center =
      side > 0 ? arch(-34.13, 34.13, -38.24) : arch(-57.25, 57.25, -38.18);
    const badge = (d = 0) => {
      let s = new T.Shape(),
        x = 28.1 + d;
      s.moveTo(-x, -28);
      s.quadraticCurveTo(-x, -31.36 - d, -24, -31.36 - d);
      s.lineTo(24, -31.36 - d);
      s.quadraticCurveTo(x, -31.36 - d, x, -28);
      s.lineTo(x, 25.9);
      s.quadraticCurveTo(x, 29.3 + d, 24.5, 29.9 + d);
      s.quadraticCurveTo(0, 33.75 + d, -24.5, 29.9 + d);
      s.quadraticCurveTo(-x, 29.3 + d, -x, 25.9);
      s.closePath();
      return s;
    };
    if (side > 0) center.holes.push(badge(0.83));
    else center.holes.push(rect(80.94, 40.5, 2.8, 0, -5.35));
    plate(half, resin, 0, 0, 7.63, center, 1.43, 0.34);
    for (const sign of [-1, 1]) {
      let wing = arch(35.45, 57.26, -38.14);
      if (side > 0) {
        let rail = plate(half, resin, 0, 0, 7.56, wing, 1.37, 0.38);
        rail.scale.x = sign;
      }
      if (side > 0)
        box(half, groove, sign * 34.77, -1.7, 7.73, 0.81, 72.25, 0.4, 0.16);
      else
        for (const [y, h] of [
          [19.8, 9.7],
          [-31.95, 11.86],
        ])
          box(half, groove, sign * 34.77, y, 9.43, 0.68, h, 0.12, 0.05);
      if (side > 0) {
        let grip = new T.Shape();
        grip.moveTo(50, -38.07);
        grip.lineTo(56.86, -38.07);
        grip.lineTo(56.86, -16);
        grip.lineTo(52.2, -17.52);
        grip.quadraticCurveTo(50, -18.48, 50, -21);
        grip.closePath();
        const a = plate(half, lip, 0, 0, 9.28, grip, 0.54, 0.34);
        a.scale.x = sign;
      } else {
        box(half, lip, sign * 53.24, -33.16, 9.52, 6.2, 9.35, 0.43, 0.21);
        const screw = group(half, "Security screw", sign * 34.7, 27.7, 0);
        function disc(r, z, m, h) {
          const a = mesh(
            screw,
            new T.CylinderGeometry(r, r, h, 40),
            m,
            0,
            0,
            z
          );
          a.rotation.x = pi / 2;
        }
        disc(3.21, 9.42, resin, 0.44);
        disc(2.56, 9.68, groove, 0.14);
        disc(1.71, 9.82, steel, 0.31);
        disc(1.11, 9.995, groove, 0.08);
        for (let i = 0; i < 6; i++)
          box(
            screw,
            steel,
            1.18 * Math.cos((i * pi) / 3),
            1.18 * Math.sin((i * pi) / 3),
            10.02,
            0.58,
            0.54,
            0.21,
            0.08
          );
      }
    }
    if (side > 0) {
      plate(half, lip, 0, 0, 7.53, badge(0.38), 1.22, 0.11);
      print(half, "label", 56.2, 63.4, 0, 0, 8.97, 0, {
        finish: "label",
        shape: badge(),
      });
    } else {
      plate(half, lip, 0, -5.35, 7.5, rect(80.18, 39.77, 2.64), 1.3, 0.12);
      print(half, "n64Caution", 79.4, 39, 0, -5.35, 9.02, 0, {
        finish: "label",
        shape: rect(79.4, 39, 2.45),
      });
      let outline = rect(30.7, 8, 3.95);
      outline.holes.push(rect(29.72, 7.02, 3.5));
      plate(half, lip, 0, 25.8, 9.42, outline, 0.17, 0.08);
      print(half, "n64Oval", 29.45, 6.94, 0, 25.8, 9.47, 0, {
        finish: "label",
        shape: rect(29.45, 6.94, 3.4),
      });
    }
  }
  plate(pak, groove, 0, 0, -0.17, arch(-57.2, 57.2, -27.9), 0.34, 0.08);
  box(pak, groove, 0, -28.31, 0, 89.3, 0.55, 9.25);
  box(pak, pcb, 0, -32.49, 0, 86, 9.6, 1.31, 0.1);
  for (let i = 0; i < 25; i++)
    for (let sign of [-1, 1]) {
      box(
        pak,
        gold,
        (i - 12) * 3.29,
        -32.92,
        sign * 0.69,
        2.32,
        8.03,
        0.095,
        0.044
      );
    }

  projectGrain(pak, (m) => m.normalMap);
  return { root: pak, size: [115.5, 77.4, 20.3] };
}
