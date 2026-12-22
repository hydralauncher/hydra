// Translucent blue PlayStation 4 case. Shell geometry by Astra (ps4-case).
// Changed here: 128.8 × 160.5 print, and no controls card, which
// only Bloodborne had.
import {
  T,
  pi,
  group,
  mesh,
  box,
  plate,
  rect,
  turn,
  word,
  plastic,
  clear,
  print,
} from "../kit.js";

export default function ps4Case({ name }) {
  const root = group(null, "PlayStation 4 case"),
    left = group(root, "Front hinge", -7),
    right = group(root, "Rear hinge", 7),
    lid = group(left, "Booklet panel", -67.5, 0, 1),
    tray = group(right, "Tray panel", 67.5, 0, 1);
  root.name = name;
  const skin = clear("Frosted polypropylene", 0x0349b4, 0.46, 0.38, 0.16),
    rim = clear("Polished return", 0x033ba2, 0.74, 0.19),
    rib = clear("Spring clip", 0x0957c5, 0.71, 0.29),
    shadow = clear("Thickened edge", 0x04236e, 0.68),
    reverse = plastic("Reverse of the insert", 0.7, 0x5f8dc9);
  const spine = group(root, "Flexible spine");
  box(spine, skin, 0, 0, 0.48, 13.8, 169, 0.96);
  for (let sign of [-1, 1]) box(spine, rim, sign * 6.53, 0, 1, 1, 168, 1.35);
  print(spine, "spine", 13.4, 160.5, 0, 0, -0.14, pi);
  mesh(spine, new T.PlaneGeometry(13.4, 160.5), reverse, 0, 0, 0.01);
  for (let p of [lid, tray]) {
    let front = p === lid,
      k = front ? -1 : 1;
    plate(p, skin, 0, 0, -0.94, rect(134.7, 170.65, 3.8), 0.88, 0.06);
    print(p, front ? "front" : "back", 128.8, 160.5, -k * 2.95, 0, -1.13, pi);
    mesh(p, new T.PlaneGeometry(128.8, 160.5), reverse, -k * 2.95, 0, -0.976);
    const frame = rect(134.6, 170.55, 3.7);
    frame.holes.push(rect(132.5, 168.25, 2.7));
    plate(p, rim, 0, 0, -0.12, frame, 5.63, 0.13);
    for (let side of [-1, 1]) {
      box(p, shadow, 0, side * 83.84, 1, 127, 0.51, 1.9);
      box(p, rim, -k * 1.9, side * 81.64, -1.13, 130, 0.48, 0.26);
      box(p, rib, k * 64.8, side * 48, 3.25, 2.6, 8, 5.9);
      box(p, shadow, k * 64.65, side * 48, 5, 3.4, 6, 0.86);
      for (let x of [-52, -27, 27, 52])
        box(p, rim, x, side * 83.3, 1, 0.62, 2, 2);
    }
    box(p, rim, k * 65, 0, -1.1, 0.48, 162, 0.32);
    box(p, shadow, k * 65.6, 0, 2.3, 1.32, 66, 4.4);
    for (let sign of [-1, 1]) {
      box(p, rim, 0, sign * 80.3, 1.9, 119, 1.18, 4.1, 0.52);
      for (let x of [-53, -22, 22, 53])
        box(p, rib, x, sign * 82.1, 2.1, 1, 3.8, 4.2);
    }
  }
  for (let panel of [lid, tray]) {
    for (let side of [-1, 1]) {
      box(panel, rim, 0, side * 82.74, 4.7, 126, 0.36, 0.78);
      box(panel, shadow, side * 65.52, 0, 0.24, 0.31, 164, 0.48);
    }
  }
  // Tapered rails guide the insert under the clips.
  for (let side of [-1, 1]) {
    const stop = new T.Shape();
    stop.moveTo(-62, 0);
    stop.lineTo(62, 0);
    stop.lineTo(57, 3.8);
    stop.lineTo(-56, 3.8);
    stop.closePath();
    const lip = plate(lid, rim, 0, side * 79.65, 0.3, stop, 3.9, 0.18);
    if (side > 0) lip.rotation.z = pi;
    box(lid, shadow, 0, side * 75.85, 1.38, 112, 0.54, 2.9);
  }
  for (let y of [-59, 59]) {
    const clip = group(lid, "Retaining clip", -65, y);
    box(clip, rim, 1, 0, 2.34, 2, 18, 4.7);
    const loop = rect(27, 18, 2.9);
    loop.holes.push(rect(17, 7.6, 2.1));
    plate(clip, rib, 14, 0, 4.06, loop, 1.06, 0.22);
    for (let side of [-1, 1])
      box(clip, rim, 14, side * 8.35, 4.74, 23, 0.7, 0.98);
    box(clip, rib, 25.4, 0, 3.33, 3.3, 13.8, 2.66, 0.82);
    box(clip, shadow, 25.4, 0, 1.92, 2.8, 8, 0.75);
  }
  const bed = group(tray, "BD cradle", 0, 0);
  for (let i = 0; i < 4; i++) {
    const a = (i * pi) / 2;
    turn(
      bed,
      rim,
      [
        [60.6, 0],
        [60.6, 4.56],
        [60.9, 4.92],
        [61.7, 4.92],
        [62.1, 4.68],
        [65, 0],
        [60.6, 0],
      ],
      80,
      a - 0.608,
      1.216
    );
    turn(
      bed,
      shadow,
      [
        [61, 0.1],
        [61, 1],
        [62, 1],
        [62, 0.1],
      ],
      80,
      a - 0.608,
      1.216
    );
    turn(
      bed,
      skin,
      [
        [59, 0],
        [61, 0.65],
        [65, 0.8],
        [66, 0],
      ],
      32,
      a + 0.609,
      pi / 2 - 1.218
    );
    for (let sign of [-1, 1]) {
      const end = group(bed, "Thumb scallop");
      end.rotation.z = a + sign * 0.608;
      box(end, rib, 0, -62.25, 2.25, 0.84, 3.42, 4.52);
    }
  }
  turn(bed, rim, [
    [8, 0],
    [8, 1.45],
    [12, 1.48],
    [13, 1.94],
    [16, 1.94],
    [17, 1.45],
    [20, 0.32],
    [20, 0],
  ]);
  turn(bed, shadow, [
    [7.9, 0],
    [8.2, 0.46],
    [11, 0.53],
    [11, 0],
  ]);
  // Three sprung catches around a rounded triangular push pad.
  for (let i = 0; i < 3; i++) {
    const tab = group(bed, "Flexure");
    tab.rotation.z = (2 * pi * i) / 3;
    turn(
      tab,
      rib,
      [
        [5.85, 0.1],
        [5.85, 4.1],
        [6.4, 4.55],
        [7.15, 4.55],
        [7.72, 3.86],
        [7.72, 3.43],
        [7.28, 3.23],
        [7.28, 0.1],
        [5.85, 0.1],
      ],
      40,
      -0.82,
      1.64
    );
    box(tab, rim, 0, -6.45, 2, 2, 1.45, 4, 0.34);
    box(tab, rib, 0, -4.7, 3.84, 2, 4.2, 1.04, 0.4);
  }
  const pad = new T.Shape();
  pad.moveTo(-0.9, 4.8);
  pad.quadraticCurveTo(0, 6.35, 0.9, 4.8);
  pad.lineTo(4.86, -2.16);
  pad.quadraticCurveTo(5.5, -3.3, 4, -3.3);
  pad.lineTo(-4, -3.3);
  pad.quadraticCurveTo(-5.5, -3.3, -4.86, -2.16);
  pad.closePath();
  plate(bed, rib, 0, 0, 3.45, pad, 1.23, 0.26);
  turn(bed, shadow, [
    [7.95, 0],
    [7.95, 1.6],
    [8.46, 1.58],
    [8.46, 0],
  ]);
  for (let radius of [12.5, 16.3, 19.5]) {
    turn(bed, shadow, [
      [radius, 1.52],
      [radius + 0.25, 1.66],
      [radius + 0.46, 1.3],
      [radius, 0.55],
    ]);
  }
  const disc = group(bed, "Blu-ray Disc", 0, 0, 2),
    silver = plastic("Optical edge", 0.19, 0xc8d1d9);
  silver.metalness = 0.7;
  turn(disc, silver, [
    [7.5, 0],
    [7.5, 1.18],
    [59.92, 1.18],
    [60, 1.1],
    [60, 0.08],
    [59.92, 0],
    [7.5, 0],
  ]);
  print(disc, "disc", 119.72, 119.72, 0, 0, 1.21, 0, {
    finish: "disc",
    inner: 7.6,
  });
  const data = new T.MeshPhysicalMaterial({
    name: "Recording layer",
    color: 0xbfc6d7,
    metalness: 0.76,
    roughness: 0.2,
    iridescence: 0.8,
    iridescenceIOR: 1.55,
  });
  mesh(disc, new T.RingGeometry(22, 58.8, 192), data, 0, 0, -0.03).rotation.y =
    pi;
  return {
    kind: "keep",
    root,
    left,
    right,
    lid,
    tray,
    spine,
    disc,
    size: [135, 171, 14],
  };
}
