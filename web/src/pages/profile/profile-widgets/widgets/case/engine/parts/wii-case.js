// White Wii keep case. Shell geometry by Astra (wii-case).
// Changed here: 129.5 mm print, and the booklet is optional.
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

export default function wiiCase({ name }) {
  const root = group(null, "Wii keep case"),
    left = group(root, "Front hinge", -7),
    right = group(root, "Rear hinge", 7),
    lid = group(left, "Booklet panel", -67.5, 0, 1),
    tray = group(right, "Tray panel", 67.5, 0, 1);
  root.name = name;
  const skin = plastic("Satin polypropylene", 0.59, 0xe0e0dc, 0.27),
    rim = plastic("Polished return", 0.29, 0xd3d3cc),
    rib = plastic("Spring clip", 0.39, 0xe2e1da),
    shadow = plastic("Reinforcement", 0.47, 0xc0c0ba);
  const spine = group(root, "Flexible spine");
  box(spine, skin, 0, 0, 0.48, 13.8, 189, 0.96);
  for (let sign of [-1, 1]) box(spine, rim, sign * 6.53, 0, 1, 1, 188, 1.35);
  print(spine, "spine", 14, 183, 0, 0, -0.14, pi);
  for (let p of [lid, tray]) {
    let front = p === lid,
      k = front ? -1 : 1;
    plate(p, skin, 0, 0, -0.94, rect(134.7, 190.65, 3.8), 0.88, 0.06);
    // The printed insert is 273 × 183 with a 14 mm spine.
    print(p, front ? "front" : "back", 129.5, 183, -k * 2.6, 0, -1.13, pi);
    const frame = rect(134.6, 190.55, 3.7);
    frame.holes.push(rect(132.5, 188.25, 2.7));
    plate(p, rim, 0, 0, -0.12, frame, 5.63, 0.13);
    for (let side of [-1, 1]) {
      box(p, shadow, 0, side * 93.84, 1, 127, 0.51, 1.9);
      box(p, rim, -k * 1.9, side * 92.35, -1.13, 130, 0.48, 0.26);
      box(p, rib, k * 64.8, side * 65, 3.25, 2.6, 8, 5.9);
      box(p, shadow, k * 64.65, side * 65, 5, 3.4, 6, 0.86);
      for (let x of [-52, -27, 27, 52])
        box(p, rim, x, side * 93.3, 1, 0.62, 2, 2);
    }
    box(p, rim, k * 65, 0, -1.1, 0.48, 184, 0.32);
    box(p, shadow, k * 65.6, 0, 2.3, 1.32, 66, 4.4);
    for (let sign of [-1, 1]) {
      box(p, rim, 0, sign * 91.75, 1.9, 119, 1.18, 4.1, 0.52);
      for (let x of [-53, -22, 22, 53])
        box(p, rib, x, sign * 92.8, 2.1, 1, 3.8, 4.2);
    }
  }
  for (let panel of [lid, tray]) {
    for (let side of [-1, 1]) {
      box(panel, rim, 0, side * 92.74, 4.7, 126, 0.36, 0.78);
      box(panel, shadow, side * 65.52, 0, 0.24, 0.31, 184, 0.48);
    }
  }
  // Molded mark on the tray, above the 120 mm disc.
  const brand = group(tray, "Wii embossing", 0, 78, 0.04);
  const resin = plastic("Mold polish", 0.33, 0xd7d8d6);
  const wMark = new T.Shape();
  wMark.moveTo(-12, 5.1);
  for (let [x, y] of [
    [-9.6, 5.1],
    [-7.7, -2.16],
    [-5.65, 5.1],
    [-3.4, 5.1],
    [-1.42, -2.16],
    [0.58, 5.1],
    [2.99, 5.1],
    [0.02, -5.1],
    [-2.65, -5.1],
    [-4.55, 1.9],
    [-6.48, -5.1],
    [-9.1, -5.1],
  ])
    wMark.lineTo(x, y);
  wMark.closePath();
  plate(brand, resin, 0, 0, 0, wMark, 0.13, 0.048);
  for (let x of [5.04, 9.17]) {
    plate(brand, resin, x, -1.47, 0, rect(2.22, 7.17, 0.17), 0.13, 0.048);
    plate(brand, resin, x, 4.14, 0, rect(2.55, 2.55, 1.27), 0.13, 0.048);
  }
  // Stapled booklet, folded spine and exposed page edges
  const booklet = group(lid, "Booklet", 0, 0, 1.52);
  const stock = plastic("Uncoated page edges", 0.81, 0xd7d3c8);
  box(booklet, stock, 0, 0, 0, 115.9, 179.6, 2.48, 0.21);
  for (let i = -4; i <= 4; i++)
    box(
      booklet,
      i % 2 ? skin : stock,
      0.06,
      0,
      i * 0.271,
      116.04,
      179.88,
      0.18,
      0.07
    );
  print(booklet, "booklet", 116.2, 180, 0, 0, 1.32, 0, { finish: "paper" });
  const fold = plastic("Booklet fold", 0.49, 0xd9d7d0);
  box(booklet, fold, -58, 0, 0, 1.52, 179.96, 2.59, 0.73);
  for (let y of [-44, 44])
    box(
      booklet,
      plastic("Staple", 0.25, 0x888987),
      -58.78,
      y,
      0,
      0.17,
      10.2,
      0.3,
      0.07
    );
  for (let side of [-1, 1]) {
    const clip = group(lid, "Booklet spring", -65, side * 76);
    box(clip, rim, 0.52, 0, 2.46, 1.8, 10.2, 5, 0.44);
    box(clip, rib, 5.3, 0, 4.95, 10.5, 9.15, 0.97, 0.45);
    box(clip, rib, 12.17, 0, 4.46, 4.42, 9.17, 0.94, 0.44).rotation.y = 0.26;
    plate(clip, rib, 17.6, 0, 3.39, rect(10.21, 9.22, 4.58), 0.88, 0.13);
    box(clip, rim, 1.2, 0, 2.5, 1.34, 14, 4.98);
    for (let p of [lid, tray]) {
      let k = p === lid ? -1 : 1;
      box(p, rim, -k * 63, side * 77, 2.26, 1.25, 15, 4.8);
      box(p, rib, -k * 60.5, side * 77, 1.32, 4.9, 1.08, 2.77);
      box(p, rim, k * 64.2, side * 66, 2.25, 2.2, 26, 4.4);
      box(p, rib, k * 62.7, side * 66, 4.4, 3.55, 9, 1.25);
    }
  }
  const bed = group(tray, "Optical disc tray");
  const trough = plastic("Recess", 0.61, 0xd5d5cf);
  turn(bed, rim, [
    [60.48, 0],
    [60.48, 0.91],
    [60.71, 1.22],
    [61.31, 1.22],
    [61.87, 0.88],
    [65.1, 0.07],
    [65.1, 0],
    [60.48, 0],
  ]);
  // One short top guard and two longer side guards, with room for fingertips.
  for (let [a, span] of [
    [pi, 0.79],
    [pi / 2 - 0.14, 1.89],
    [-pi / 2 + 0.14, 1.89],
  ]) {
    turn(
      bed,
      rib,
      [
        [60.65, 0.18],
        [60.65, 4.32],
        [60.92, 4.74],
        [61.39, 4.98],
        [62.51, 4.99],
        [63.2, 4.74],
        [65.84, 1.45],
        [66, 0.31],
        [65.93, 0],
        [60.65, 0.18],
      ],
      96,
      a - span / 2,
      span
    );
    for (let sign of [-1, 1]) {
      const end = group(bed, "Rounded guard stop");
      end.rotation.z = a + (sign * span) / 2;
      box(end, rib, 0, -62.37, 2.43, 1.4, 3.44, 4.81, 0.64);
    }
  }
  turn(bed, rim, [
    [8.2, 0],
    [8.2, 1.19],
    [12, 1.42],
    [13, 1.94],
    [16, 1.94],
    [16.4, 1.54],
    [19, 0.22],
    [19, 0],
  ]);
  turn(bed, trough, [
    [0, 0.03],
    [0, 0.32],
    [9.52, 0.32],
    [9.52, 0],
  ]);
  for (let i = 0; i < 4; i++) {
    let finger = group(bed, "Quarter release spring");
    finger.rotation.z = (i * pi) / 2;
    turn(
      finger,
      rib,
      [
        [5.9, 0.2],
        [5.9, 4.28],
        [6.3, 4.54],
        [7.13, 4.54],
        [7.74, 3.83],
        [7.74, 3.45],
        [7.26, 3.2],
        [7.26, 0.2],
        [5.9, 0.2],
      ],
      32,
      -0.525,
      1.05
    );
    box(finger, rim, 0, -7.96, 1.07, 2.18, 3.97, 1.75, 0.39);
    let petal = new T.Shape();
    petal.moveTo(0, -0.8);
    petal.lineTo(-3.76, -4.66);
    petal.quadraticCurveTo(0, -7.87, 3.76, -4.66);
    petal.closePath();
    plate(finger, rib, 0, 0, 3.46, petal, 0.93, 0.14);
  }

  const disc = group(bed, "Wii optical disc", 0, 0, 2),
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
    booklet,
    size: [135, 191, 14],
  };
}
