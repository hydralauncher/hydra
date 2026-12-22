// Clear PlayStation 3 case with the raised header. Shell geometry by Astra
// (ps3-case). Changed here: 128 × 148 print, and a plain insert reverse and a
// optional booklet instead of the one game's stickers and online pass.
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

export default function ps3Case({ name }) {
  const root = group(null, "PlayStation 3 case"),
    left = group(root, "Front hinge", -7),
    right = group(root, "Rear hinge", 7),
    lid = group(left, "Booklet panel", -67.5, 0, 1),
    tray = group(right, "Tray panel", 67.5, 0, 1);
  root.name = name;
  const skin = clear("Frosted polypropylene", 0xcad3da, 0.093, 0.38, 0.16),
    rim = clear("Polished return", 0xadb7bf, 0.52, 0.19),
    rib = clear("Spring clip", 0xdce3e6, 0.57, 0.29),
    shadow = clear("Thickened edge", 0x65727b, 0.49),
    ink = clear("Embossed resin", 0xb3bdc6, 0.32, 0.17),
    reverse = plastic("Reverse of the insert", 0.7, 0xe9e9e6);
  const spine = group(root, "Flexible spine");
  box(spine, skin, 0, 0, 0.48, 13.8, 169, 0.96);
  for (let sign of [-1, 1]) box(spine, rim, sign * 6.53, 0, 1, 1, 168, 1.35);
  print(spine, "spine", 13, 148, 0, -7, -0.14, pi);
  mesh(spine, new T.PlaneGeometry(13, 148), reverse, 0, -7, 0.01);
  for (let p of [lid, tray]) {
    let front = p === lid,
      k = front ? -1 : 1;
    plate(p, skin, 0, 0, -0.94, rect(134.7, 170.65, 3.8), 0.88, 0.06);
    // The Blu-ray insert is 269 × 148 with a 13 mm spine.
    print(p, front ? "front" : "back", 128, 148, -k * 3.3, -7, -1.13, pi);
    mesh(p, new T.PlaneGeometry(128, 148), reverse, -k * 3.3, -7, -0.976);
    const frame = rect(134.6, 170.55, 3.7);
    frame.holes.push(rect(132.5, 168.25, 2.7));
    plate(p, rim, 0, 0, -0.12, frame, 5.63, 0.13);
    for (let side of [-1, 1]) {
      box(p, shadow, 0, side * 83.84, 1, 127, 0.51, 1.9);
      box(p, rim, -k * 1.9, -7 + side * 75.26, -1.13, 130, 0.48, 0.26);
      box(p, rib, k * 64.8, side * 48, 3.25, 2.6, 8, 5.9);
      box(p, shadow, k * 64.65, side * 48, 5, 3.4, 6, 0.86);
      for (let x of [-52, -27, 27, 52])
        box(p, rim, x, side * 83.3, 1, 0.62, 2, 2);
    }
    box(p, rim, k * 65, -7, -1.1, 0.48, 150, 0.32);
    box(p, shadow, k * 65.6, 0, 2.3, 1.32, 66, 4.4);
    box(p, rim, 0, 68.8, 1, 130, 0.65, 2);
    box(p, skin, 0, 76, 1, 131, 13.6, 1.85);
  }
  const badge = group(lid, "Embossed header", 0, 76, -1.14);
  badge.rotation.y = pi;

  word(badge, ink, "Blu-ray Disc", 51, -3.3, 0.13, 16, 1.94, 0.21);
  word(
    badge,
    ink,
    "M2 0 L6 0 L4 4 C13 0 16 10 5 10 Q-1 10 0 6 Z M3 7 C3 10 10 8 9 6 C9 4 3 5 3 7 Z M8 0 C32 -2 28 12 13 10 Q30 5 8 1 Z",
    51,
    1.4,
    0.13,
    16,
    5.2,
    0.21
  );
  for (let panel of [lid, tray]) {
    for (let side of [-1, 1]) {
      box(panel, rim, 0, side * 82.74, 4.7, 126, 0.36, 0.78);
      box(panel, shadow, side * 65.52, 0, 0.24, 0.31, 164, 0.48);
    }
  }
  const booklet = group(lid, "Booklet", -1, -7);
  box(booklet, plastic("Cut stock", 0.9, 0xcac9c5), 0, 0, 1.46, 116, 142, 0.37);
  print(booklet, "booklet", 116, 142, 0, 0, 1.66, 0, { finish: "paper" });
  for (let y of [-61, 49]) {
    const clip = group(lid, "Cantilever", -63, y);
    box(clip, rim, 0, 0, 2.2, 2.2, 11, 4.5);
    box(clip, rib, 8, 0, 4.51, 17, 11, 0.96, 0.46);
    box(clip, rib, 18.3, 0, 3.69, 5.7, 10.9, 0.95, 0.45).rotation.y = 0.34;
    plate(clip, rib, 23.2, 0, 2.4, rect(8, 10.8, 3.86), 0.85);
  }
  const bed = group(tray, "BD cradle", 0, -6);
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
      a - 0.566,
      1.132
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
      a - 0.566,
      1.132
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
      a + 0.57,
      pi / 2 - 1.14
    );
    for (let sign of [-1, 1]) {
      const end = group(bed, "Thumb scallop");
      end.rotation.z = a + sign * 0.566;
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
  for (let i = 0; i < 12; i++) {
    let tab = group(bed, "Snap finger");
    tab.rotation.z = (2 * pi * i) / 12;
    box(tab, rib, 0, 6.45, 2, 2.55, 1.54, 4, 0.45);
    box(tab, rib, 0, 5.33, 4.17, 2.4, 4.34, 1.24, 0.59);
    box(tab, rim, 0, 7.23, 3.61, 2.38, 0.93, 0.87, 0.42);
  }
  turn(
    bed,
    rib,
    [
      [0, 0],
      [0, 4.08],
      [2.86, 4.08],
      [3.22, 3.9],
      [3.22, 0],
    ],
    64
  );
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
    booklet,
    size: [135, 171, 14],
  };
}
