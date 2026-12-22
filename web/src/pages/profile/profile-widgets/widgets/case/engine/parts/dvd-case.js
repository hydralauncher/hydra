// Black DVD keep case: PlayStation 2 and GameCube.
// Shell geometry by Astra (ps2-case). Changed here: the print is 129.5 mm wide
// instead of 133.6, the disc size is a parameter, the booklet is optional,
// and all art is a slot.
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
  print,
  mergeVertices,
} from "../kit.js";

export default function dvdCase({ name, disc: size = 120, memoryCard = true }) {
  const root = group(null, "DVD keep case"),
    left = group(root, "Front hinge", -7),
    right = group(root, "Rear hinge", 7),
    lid = group(left, "Booklet panel", -67.5, 0, 1),
    tray = group(right, "Tray panel", 67.5, 0, 1);
  const dr = (size - 120) / 2,
    bedY = memoryCard ? -26 : 0,
    grow = (points) => points.map(([r, z]) => [r + dr, z]);
  root.name = name;
  const matte = plastic("Fine stipple", 0.63, 0x16171a, 0.48),
    edge = plastic("Polished rim", 0.26),
    satin = plastic("Spring tabs", 0.39),
    ink = plastic("Mold lettering", 0.22, 0x080a0e),
    well = plastic("Disc recess", 0.55, 0x101114, 0.24),
    glossy = plastic("Sleeve seam", 0.31, 0x0c0d10);
  const reverse = plastic("Reverse of the insert", 0.7, 0xe9e9e6);
  well.userData.floor = true;
  const spine = group(root, "Flexible spine");
  box(spine, matte, 0, 0, 0.46, 13.8, 189, 0.92);
  print(spine, "spine", 14, 183, 0, 0, -0.045, pi);
  const holder = group(tray, "Memory card holder", 0, 69);
  holder.visible = memoryCard;
  for (const side of [-1, 1]) {
    const panel = side === 1 ? tray : lid;
    let shape = rect(134.7, 190.7, 3);
    for (const sign of [-1, 1]) {
      if (side < 0) shape.holes.push(rect(31, 11.8, 5.85, -47, sign * 76));
      else if (memoryCard)
        for (const sx of [-1, 1])
          shape.holes.push(rect(7.6, 2.2, 0.9, 22 * sx, 69 + sign * 21));
    }
    if (side > 0) slots(shape, bedY);
    plate(panel, matte, 0, 0, -0.9, shape, 0.8, 0.1);
    // The printed insert is 273 × 183 with a 14 mm spine, so a face is 129.5 wide.
    print(
      panel,
      side > 0 ? "back" : "front",
      129.5,
      183,
      -side * 2.6,
      0,
      -1.06,
      pi
    );
    // The slots under the lid's clips show the back of the insert.
    if (side < 0)
      mesh(panel, new T.PlaneGeometry(129.5, 183), reverse, 2.6, 0, -1.03);
    for (let sign of [-1, 1]) {
      box(panel, glossy, 0, sign * 91.8, -1.06, 132, 0.35, 0.13);
      box(panel, edge, 0, sign * 94.75, 2.89, 128.8, 1.15, 5.95);
      for (let x = -55; x <= 55; x += 11)
        box(panel, satin, x, sign * 93.92, 1.8, 0.48, 0.65, 3.8);
      let corner = new T.Shape();
      corner.absarc(0, 0, 2.95, 0, pi / 2);
      corner.absarc(0, 0, 2.03, pi / 2, 0, true);
      corner.closePath();
      let a = plate(
        panel,
        edge,
        side * 64.25,
        sign * 92.25,
        0,
        corner,
        5.75,
        0.1
      );
      a.scale.set(side, sign, 1);
      box(panel, edge, side * 66.75, sign * 69, 2.86, 1.13, 46.6, 5.9);
      box(panel, satin, side * 65.8, sign * 67, 3.4, 1.2, 8, 2.4);
      box(
        panel,
        edge,
        side * 65,
        sign * 67,
        side > 0 ? 6.1 : 4.7,
        1,
        6,
        side > 0 ? 2.9 : 1
      );
    }
    box(panel, edge, side * 66.75, 0, 1.15, 1.12, 93, 2.42);
    box(panel, satin, side * 65.4, 0, 1.93, 2.3, 92, 0.94, 0.42);
    box(panel, edge, -side * 66.65, 0, 1, 1, 188, 2.2);
    box(spine, edge, side * 6.25, 0, 0.9, 1.3, 189, 1.65, 0.58);
    box(spine, satin, side * 7, 0, 0.09, 0.75, 188, 0.42);
  }
  // Rounded spring tongues: bend the entire solid along its length.
  for (let sign of [-1, 1]) {
    let clip = group(lid, "Manual clip", -62, sign * 76);
    box(clip, edge, 0, 0, 2.6, 2, 10, 5.4);

    let s = new T.Shape();
    s.moveTo(0, 4.4);
    s.bezierCurveTo(10, 4.4, 11, 1.4, 17, 1.4);
    s.bezierCurveTo(22, 1.4, 24, 3, 28, 3);
    s.lineTo(28, 3.8);
    s.bezierCurveTo(24, 3.8, 22, 2.2, 17, 2.2);
    s.bezierCurveTo(11, 2.2, 10, 5.2, 0, 5.2);
    s.closePath();
    s.userData = { steps: 24 };
    let a = plate(clip, satin, 0, 4.7, 0, s, 9.4, 0.15);
    a.rotation.x = pi / 2;
    let pos = a.geometry.attributes.position;
    for (let i = 0; i < pos.count; i++)
      if (pos.getX(i) > 23) {
        let z = pos.getZ(i) - 4.7;
        pos.setX(
          i,
          23 + (pos.getX(i) - 23) * Math.sqrt(Math.max(0.02, 1 - (z * z) / 25))
        );
      }
    a.geometry = mergeVertices(a.geometry);
    a.geometry.computeVertexNormals();
  }
  // L-section stops with curved corners, top lips and spring catches
  for (let sx of [-1, 1])
    for (let sy of [-1, 1]) {
      let corner = group(holder, "Card stop");
      corner.scale.set(sx, sy, 1);
      let s = new T.Shape();
      s.moveTo(10, 20);
      s.lineTo(25, 22);
      s.absarc(25, 20, 2, pi / 2, 0, true);
      s.lineTo(27, 8);
      s.lineTo(26, 8);
      s.lineTo(26, 20);
      s.absarc(25, 20, 1, 0, pi / 2);
      s.lineTo(10, 21);
      s.closePath();
      plate(corner, satin, 0, 0, 0.02, s, 9.12, 0.14);
      box(corner, edge, 22, 20.1, 8.75, 6.8, 2.2, 0.87, 0.31);
      box(corner, satin, 26, 10, 5, 1.22, 4, 8, 0.35);
    }
  plate(
    holder,
    ink,
    -19,
    0,
    0,
    new T.Shape(
      [
        [-1, 0],
        [1, 5],
        [1, -5],
      ].map((v) => new T.Vector2(...v))
    ),
    0.19
  );

  if (memoryCard) word(holder, ink, "MEMORY CARD", 0, -8, 0.13, 34, 3.45, 0.21);
  if (memoryCard) word(holder, ink, "HOLDER", 0, -12.6, 0.13, 20, 3.45, 0.21);

  const bed = group(tray, "Disc well", 0, bedY);

  function slots(shape, y) {
    for (let i = 0; i < 3; i++) {
      let a = (i * 2 * pi) / 3 - pi / 2;
      let points = [
        [6, -0.7],
        [10, -0.7],
        [15, -4.7],
        [16, -4.6],
        [16, -3.6],
        [11.5, 0],
        [16, 3.6],
        [16, 4.6],
        [15, 4.7],
        [10, 0.7],
        [6, 0.7],
      ];
      shape.holes.push(
        new T.Path(
          points.map(
            ([u, v]) =>
              new T.Vector2(
                u * Math.cos(a) - v * Math.sin(a),
                y + u * Math.sin(a) + v * Math.cos(a)
              )
          )
        )
      );
    }
  }
  let floor = new T.Shape();
  floor.absarc(0, 0, 60.84 + dr, 0, pi * 2);
  slots(floor, 0);
  let floorMesh = mesh(bed, new T.ShapeGeometry(floor, 96), well, 0, 0, 0.135);

  turn(
    bed,
    edge,
    grow([
      [60.1, 0.12],
      [60.1, 1.42],
      [60.3, 1.68],
      [60.65, 1.68],
      [61, 1.44],
      [61, 0.12],
    ])
  );
  // Roll the crown below the disc in four scalloped finger recesses.
  let profile = grow([
    [60.78, 0],
    [60.78, 4.73],
    [60.94, 5.08],
    [61.25, 5.28],
    [62, 5.27],
    [63, 4.98],
    [64, 4.38],
    [65, 3.52],
    [65.8, 2.38],
    [66.4, 1.17],
    [66.73, 0],
  ]);
  let crown = turn(bed, matte, profile, 72);
  // Unwrap the sloped wall along its circumference, including the vertical lip.
  let pos = crown.geometry.attributes.position;
  let uv = crown.geometry.attributes.uv;
  for (let i = 0; i < pos.count; i++)
    uv.setXY(
      i,
      (Math.floor(i / profile.length) * 432) / 72,
      i % profile.length
    );
  for (let i = 0; i < pos.count; i++) {
    let a = Math.atan2(pos.getY(i), pos.getX(i));
    let cut = Math.sqrt(
      Math.max(0, 1 - (Math.abs(Math.cos(2 * a)) / 0.47) ** 2)
    );
    pos.setZ(i, pos.getZ(i) * (1 - 0.91 * cut));
  }
  crown.geometry.computeVertexNormals();
  for (let i = 0; i < 4; i++) {
    let a = (i * pi) / 2;
    turn(
      bed,
      edge,
      grow([
        [60.75, 0.2],
        [60.75, 4.82],
        [60.94, 5.15],
        [61.3, 5.34],
        [61.7, 5.25],
        [61.7, 0.1],
      ]),
      48,
      a - 0.53,
      1.06
    );
  }
  // Three independent push tabs
  turn(bed, satin, [
    [17, 0.1],
    [17, 0.44],
    [17.4, 0.61],
    [17.8, 0.44],
    [17.8, 0.1],
  ]);
  for (let i = 0; i < 3; i++)
    turn(
      bed,
      edge,
      [
        [8, 0.1],
        [8, 1.9],
        [8.25, 2.14],
        [10, 2.14],
        [10.45, 1.8],
        [11, 0.14],
      ],
      56,
      (i * 2 * pi) / 3 + 0.12,
      (2 * pi) / 3 - 0.24
    );
  for (let i = 0; i < 3; i++) {
    let finger = group(bed, "Release petal");
    finger.rotation.z = (i * 2 * pi) / 3;
    let s = new T.Shape();
    s.moveTo(0, 0.68);
    s.lineTo(10.2, 7.1);
    s.quadraticCurveTo(0, 22, -10.2, 7.1);
    s.closePath();
    plate(finger, satin, 0, 0, 0.18, s, 0.72, 0.13);
    turn(
      finger,
      edge,
      [
        [5.4, 0.9],
        [5.4, 5.35],
        [5.7, 5.7],
        [6.3, 5.7],
        [7.67, 4.25],
        [7.67, 3.8],
        [7.15, 3.35],
        [7.15, 0.9],
      ],
      36,
      pi - 0.85,
      1.7
    );
  }
  let button = new T.Shape();
  button.moveTo(0, 5.6);
  button.lineTo(-4.84, -2.8);
  button.lineTo(4.84, -2.8);
  button.closePath();
  plate(bed, satin, 0, 0, 0.9, button, 4.72, 0.27);
  const disc = group(bed, "DVD", 0, 0, 2.18),
    silver = plastic("Reflective foil", 0.21, 0xc0c4ca);
  silver.metalness = 0.74;
  turn(disc, silver, [
    [7.5, 0],
    [7.5, 1.18],
    [59.94 + dr, 1.18],
    [60 + dr, 1.1],
    [60 + dr, 0.09],
    [59.94 + dr, 0],
    [7.5, 0],
  ]);
  print(disc, "disc", 119.4 + dr * 2, 119.4 + dr * 2, 0, 0, 1.34, 0, {
    finish: "disc",
    inner: 8.7,
  });
  // Under the clips, for a game that has a scan of its booklet.
  const booklet = group(lid, "Booklet");
  box(
    booklet,
    plastic("Page edges", 0.85, 0xd8d5cc),
    1.5,
    0,
    0.95,
    118,
    180,
    1.5,
    0.2
  );
  print(booklet, "booklet", 118, 180, 1.5, 0, 1.73, 0, { finish: "paper" });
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
