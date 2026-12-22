// Super Nintendo Game Pak, North American shell. Geometry by Astra (snes-case).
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

export default function snesCart({ shell = 0x97949a }) {
  const pak = group(null, "Game Pak");
  // Every plastic follows the color sampled from the cartridge scan.
  const tone = (k) => new T.Color(shell).multiplyScalar(k);
  const resin = plastic("Pebbled grey ABS", 0.54, tone(1), 0.21);
  const lip = plastic("Satin mold edge", 0.37, tone(0.99));
  const groove = plastic("Joint", 0.7, tone(0.38));
  const steel = plastic("Gamebit fasteners", 0.26, 0xa1987e);
  steel.metalness = 0.79;
  const gold = plastic("Contact pads", 0.24, 0xc69b47);
  gold.metalness = 0.72;
  const pcb = plastic("Circuit board", 0.44, 0x28583c);
  // SNS-006 US shell. Recesses leave the connector edge open.
  const shade = plastic("Recess shade", 0.62, tone(0.8));
  const inset = plastic("Lower grip", 0.59, tone(0.97), 0.23);
  const dark = plastic("Connector cavity", 0.69, 0x242126);
  box(pak, groove, 0, 4, 0.02, 135.37, 72.11, 0.61, 0.29);
  for (let side of [-1, 1]) {
    box(pak, resin, side * 52, 4, 2.88, 31.72, 71.94, 5.43, 0.44);
    box(pak, resin, side * 52, 4, -3.11, 31.72, 71.94, 5.84, 0.46);
    box(pak, shade, side * 56.6, -37.65, 0, 22.44, 11.94, 10.88, 0.49);
    box(pak, groove, side * 57, -1.83, 5.91, 21.5, 82.04, 0.81, 0.38);
  }
  box(pak, resin, 0, 4.16, 0, 92.4, 79.18, 11.74, 0.65);
  box(pak, dark, 0, -31, 0, 91, 3.8, 9);
  box(pak, inset, 0, -25.72, 5.92, 92.22, 36.03, 1.68, 0.64);
  box(pak, resin, 0, -41.41, 5.78, 92, 4.52, 1.5, 0.26);
  // The shallow center ramp blends into the lower grip.
  const ramp = box(pak, inset, 0, -19.58, 6.93, 25.4, 22.4, 0.85, 0.39);
  ramp.rotation.x = 0.056;
  for (let k of [-1, 1]) {
    const fillet = box(
      pak,
      lip,
      k * 12.7,
      -19.58,
      6.96,
      0.68,
      22.3,
      0.71,
      0.33
    );
    fillet.rotation.x = 0.056;
  }
  for (let side of [-1, 1]) {
    for (let i = 0; i < 6; i++)
      box(
        pak,
        resin,
        side * 56.5,
        33.08 - 13.96 * i,
        6.48,
        22.75,
        13.59,
        2.41,
        0.4
      );
    box(pak, lip, side * 44.23, 0, 7.53, 4.58, 87.36, 4.54, 0.87);
  }
  // Arched transition into the central finger recess.
  const relief = rect(91.55, 52.24, 1.54);
  plate(pak, resin, 0, 17.44, 5.64, relief, 3.83, 0.24);
  box(pak, lip, 0, -8.25, 8.17, 85.2, 1.56, 2.42, 0.71);
  plate(pak, shade, 0, 24.49, 9.71, rect(84.88, 38.39, 1.73), 0.055, 0.035);
  print(pak, "label", 84.05, 38.01, 0, 24.74, 9.87, 0, {
    finish: "label",
    shape: rect(84.05, 38.01, 1.56),
  });
  print(pak, "labelTop", 83.8, 13.25, 0, 43.89, 2.95, 0, {
    finish: "label",
  }).rotation.x = -pi / 2;
  for (let side of [-1, 1]) {
    const x = side * 56.12,
      y = -37.33;
    for (let [mat, r, z] of [
      [lip, 2.89, 7.68],
      [dark, 2.53, 7.78],
      [steel, 1.59, 7.9],
      [groove, 0.57, 8.04],
    ]) {
      const screw = mesh(
        pak,
        new T.CylinderGeometry(r, r, 0.21, mat === steel ? 6 : 36),
        mat,
        x,
        y,
        z
      );
      screw.rotation.x = pi / 2;
    }
    for (let j = 0; j < 6; j++) {
      const a = (j * pi) / 3;
      box(
        pak,
        steel,
        x + 1.53 * Math.cos(a),
        y + 1.53 * Math.sin(a),
        7.99,
        0.56,
        0.48,
        0.22,
        0.07
      ).rotation.z = a;
    }
  }
  // Ribbed rear shell and two keying slots.
  box(pak, groove, 0, 4, -6.49, 135.37, 71.65, 1.59, 0.48);
  for (let i = 0; i < 5; i++)
    box(pak, resin, 0, 33.07 - i * 13.96, -8.07, 135.78, 13.5, 3.35, 0.42);
  box(pak, resin, 0, -36.81, -8.07, 106.34, 13.54, 3.35, 0.39);
  for (let sign of [-1, 1]) {
    box(pak, resin, sign * 63.21, -36.81, -8.07, 9.32, 13.54, 3.35, 0.39);
    box(pak, dark, sign * 55.93, -37.52, -6.09, 5.39, 12.17, 1.12, 0.51);
  }
  box(pak, lip, 0, 12.21, -9.6, 81.97, 32.89, 0.52, 0.24);
  print(pak, "snesCaution", 79.61, 30.85, 0, 12.21, -9.9, pi, {
    finish: "label",
    shape: rect(79.61, 30.85, 1.3),
  });
  print(pak, "snesOval", 30, 7.54, 0, -22.77, -9.82, pi, {
    finish: "label",
    shape: rect(30, 7.54, 3.57),
  });
  box(pak, pcb, 0, -36.26, 0, 62, 12.39, 1.42);
  for (let s of [-1, 1])
    for (let i = -11; i <= 11; i++)
      box(pak, gold, i * 2.54, -38.62, s * 0.749, 1.81, 7.3, 0.091, 0.04);

  projectGrain(pak, (m) => m.normalMap);
  return { root: pak, size: [135.8, 87.6, 19.8] };
}
