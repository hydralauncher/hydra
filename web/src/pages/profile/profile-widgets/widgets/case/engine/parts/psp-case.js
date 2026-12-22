// Clear PSP case with a UMD. Shell geometry by Astra (psp-case).
// Changed here: 99.4 mm print, and one print for the whole UMD face.
import {
  T,
  pi,
  group,
  mesh,
  box,
  plate,
  rect,
  turn,
  plastic,
  print,
  mergeVertices,
} from "../kit.js";

function shifted(shape, dy) {
  return new T.Shape(
    shape.getPoints(24).map((p) => new T.Vector2(p.x, p.y + dy))
  );
}

export default function pspCase({ name }) {
  const root = group(null, "PSP case"),
    left = group(root, "Front hinge", -7),
    right = group(root, "Rear hinge", 7),
    lid = group(left, "Booklet panel", -52.5, 0, 1),
    tray = group(right, "Tray panel", 52.5, 0, 1);
  root.name = name;
  const matte = plastic("Frosted polypropylene", 0.59, 0xb6b9b8, 0.18);
  const edge = plastic("Molded edges", 0.235, 0x859195);
  const satin = plastic("Clips", 0.33, 0x9ca6a8);
  const glossy = plastic("Sealed sleeve edge", 0.22, 0x677175);
  const well = plastic("Carrier recess", 0.46, 0x9ba5a6);
  const glass = new T.MeshPhysicalMaterial({
    name: "Translucent ribs",
    color: 0xb8c6c8,
    transparent: true,
    opacity: 0.58,
    roughness: 0.28,
    clearcoat: 0.65,
    depthWrite: false,
    side: T.DoubleSide,
  });
  const paper = plastic("Paper stock", 0.8, 0xc1bba7);
  const reverse = plastic("Reverse of the insert", 0.7, 0xe9e9e6);
  well.userData.floor = true;
  const booklet = group(lid, "Booklet", 0.7, 0, 0);
  box(booklet, paper, 0, 0, 1.08, 96.2, 150.4, 1.92, 0.17);
  for (let i = 0; i < 8; i++)
    box(booklet, glossy, 48.12, 0, 0.26 + i * 0.227, 0.09, 149.8, 0.047, 0.01);

  print(booklet, "booklet", 96.2, 150.4, 0, 0, 2.1, 0, { finish: "paper" });
  for (let s of [-1, 1]) {
    box(booklet, edge, -47.55, s * 45, 2.19, 0.25, 7.9, 0.17, 0.08);
  }

  const spine = group(root, "Flexible spine");
  box(spine, matte, 0, 0, 0.46, 13.8, 175, 0.92);
  print(spine, "spine", 13.8, 171, 0, 0, -0.045, pi);
  for (const side of [-1, 1]) {
    const panel = side === 1 ? tray : lid;
    let shape = rect(104.7, 176.7, 3);
    for (const sign of [-1, 1]) {
      if (side < 0) shape.holes.push(rect(31, 11.8, 5.85, -32, sign * 65));
    }
    plate(panel, matte, 0, 0, -0.9, shape, 0.8, 0.1);
    // UMD sleeves scan at 0.581 wide to tall.
    print(
      panel,
      side > 0 ? "back" : "front",
      99.4,
      171,
      -side * 2.6,
      0,
      -1.06,
      pi
    );
    // The slots under the lid's clips show the back of the insert.
    if (side < 0)
      mesh(panel, new T.PlaneGeometry(99.4, 171), reverse, 2.6, 0, -1.03);
    for (let sign of [-1, 1]) {
      box(panel, glossy, 0, sign * 85.8, -1.06, 101, 0.35, 0.13);
      box(panel, edge, 0, sign * 87.75, 2.89, 98.8, 1.15, 5.95);
      for (let x = -44; x <= 44; x += 11)
        box(panel, satin, x, sign * 86.92, 1.8, 0.48, 0.65, 3.8);
      let corner = new T.Shape();
      corner.absarc(0, 0, 2.95, 0, pi / 2);
      corner.absarc(0, 0, 2.03, pi / 2, 0, true);
      corner.closePath();
      let a = plate(
        panel,
        edge,
        side * 49.25,
        sign * 85.25,
        0,
        corner,
        5.75,
        0.1
      );
      a.scale.set(side, sign, 1);
      box(panel, edge, side * 51.75, sign * 62, 2.86, 1.13, 46.6, 5.9);
      box(panel, satin, side * 50.8, sign * 60, 3.4, 1.2, 8, 2.4);
      box(
        panel,
        edge,
        side * 50,
        sign * 60,
        side > 0 ? 6.1 : 4.7,
        1,
        6,
        side > 0 ? 2.9 : 1
      );
    }
    box(panel, edge, side * 51.75, 0, 1.15, 1.12, 79, 2.42);
    box(panel, satin, side * 50.4, 0, 1.93, 2.3, 78, 0.94, 0.42);
    box(panel, edge, -side * 51.65, 0, 1, 1, 174, 2.2);
    box(spine, edge, side * 6.25, 0, 0.9, 1.3, 175, 1.65, 0.58);
    box(spine, satin, side * 7, 0, 0.09, 0.75, 174, 0.42);
  }
  // Rounded spring tongues: bend the entire solid along its length.
  for (let sign of [-1, 1]) {
    let clip = group(lid, "Manual clip", -49, sign * 65);
    box(clip, edge, 0, 0, 2.6, 2, 10, 5.4);

    let s = new T.Shape();
    s.moveTo(0, 4.4);
    s.bezierCurveTo(10, 4.4, 11, 2.42, 17, 2.42);
    s.bezierCurveTo(22, 2.42, 24, 3, 28, 3);
    s.lineTo(28, 3.8);
    s.bezierCurveTo(24, 3.8, 22, 3.22, 17, 3.22);
    s.bezierCurveTo(11, 3.22, 10, 5.2, 0, 5.2);
    s.closePath();
    s.userData = { steps: 24 };
    let a = plate(clip, glass, 0, 4.7, 0, s, 9.4, 0.15);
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
  // UMD carrier. The boss and the optical pickup opening expose the disc below.
  const carrier = group(tray, "UMD cradle");
  carrier.scale.y = -1;
  const white = plastic("UMD shell", 0.33, 0xd3d3cf);
  const seam = plastic("Housing seam", 0.45, 0x82858a);

  const chrome = plastic("Steel drive hub", 0.25, 0xbac0c5);
  chrome.metalness = 0.73;
  function outline(offset = 0) {
    let r = 32.4 - offset,
      s = new T.Shape();
    s.absarc(0, 0, r, 0, pi);
    const bottom = -31.45 + offset;
    s.lineTo(-r, -20.4);
    s.quadraticCurveTo(-r, -24.3, -28.3, -25.5 + offset);
    s.bezierCurveTo(-21, bottom + 1, -9, bottom, 0, bottom);
    s.bezierCurveTo(9, bottom, 21, bottom + 1, 28.3, -25.5 + offset);
    s.quadraticCurveTo(r, -24.3, r, -20.4);
    s.closePath();
    return s;
  }
  const seat = outline(-1.65);
  seat.holes.push(outline(-0.62));
  plate(tray, well, 0, 0, 0, seat, 0.83, 0.14);
  for (let sign of [-1, 1]) {
    const side = group(carrier, "Spring catch");
    side.scale.x = sign;
    // Two broad guides with an independent, rounded retaining lip
    box(side, glass, 33.6, 15, 2.4, 1.35, 14, 4.96, 0.55);
    box(side, satin, 33.58, 18, 3.54, 1.15, 11.8, 7.15, 0.42);
    box(side, edge, 32.66, 18, 6.85, 2.98, 11.6, 1.05, 0.51);
    box(side, glass, 12, 31.76, 2.3, 14, 1.5, 4.78, 0.42);
    box(side, satin, 11.5, 31.75, 3.1, 8.35, 1.23, 6.42, 0.51);
    for (let j of [-1, 1])
      box(side, glass, 34.93, 18 + j * 4, 1.8, 2.1, 0.65, 3.67);
    turn(
      side,
      satin,
      [
        [32.98, 0],
        [32.98, 4.76],
        [33.32, 5.15],
        [34.15, 5.15],
        [34.64, 4.65],
        [34.64, 0],
      ],
      42,
      0.21,
      0.76
    );
    turn(
      side,
      edge,
      [
        [31.1, 6.46],
        [31.1, 6.88],
        [31.65, 7.27],
        [33.94, 7.27],
        [34.37, 6.92],
        [34.37, 4.48],
        [32.98, 4.48],
        [32.98, 6.37],
      ],
      22,
      0.43,
      0.28
    );
    for (let j of [0.28, 0.58, 0.86]) {
      let tab = box(
        side,
        glass,
        35.42 * Math.sin(j),
        -35.42 * Math.cos(j),
        1.77,
        0.7,
        2.34,
        3.66
      );
      tab.rotation.z = j;
    }
    for (let j of [21, -15]) box(side, satin, 20, j, 1.01, 8, 2.3, 1.98, 0.49);
  }
  // Fine circular tooling rings on the floor of the cradle
  for (let r of [12, 12.85, 29.3])
    turn(carrier, satin, [
      [r - 0.28, 0],
      [r - 0.18, 0.19],
      [r, 0.27],
      [r + 0.18, 0.19],
      [r + 0.28, 0],
    ]);
  // Latch gussets and shallow ejection marks.
  for (let side of [-1, 1]) {
    for (let end of [-1, 1]) {
      const x = side * 43,
        y = end * 78;
      mesh(tray, new T.TorusGeometry(1.37, 0.084, 8, 36), satin, x, y, 0.04);
      box(tray, glass, side * 46.2, end * 86.1, 2.38, 0.67, 2.55, 4.92);
    }
  }
  const umd = group(tray, "Universal Media Disc", 0, 0, 2.02);
  let back = outline();
  back.holes.push(new T.Path().absarc(0, 0, 8.58, 0, pi * 2));
  back.holes.push(rect(20.8, 8.6, 1.04, -21.58, 0));
  plate(umd, white, 0, 0, 0.1, back, 0.65, 0.1);
  let wall = outline(0.09);
  wall.holes.push(new T.Path().absarc(0, 0, 30.54, 0, pi * 2));

  // Leave clearance at the pickup end of the radial window.
  plate(umd, white, 0, 0, 0.88, wall, 2.23, 0.09);
  let lip = outline(0.1);
  lip.holes.push(new T.Path().absarc(0, 0, 29.57, 0, pi * 2));
  plate(umd, white, 0, 0, 3.23, lip, 0.72, 0.11);
  let stripe = outline(0.02);
  stripe.holes.push(outline(0.32));
  plate(umd, seam, 0, 0, 3.14, stripe, 0.1, 0.02);
  const disc = group(umd, "60 mm optical disc");
  // Concentric stampings surround the metal spindle. Four weld points sit in recesses.
  turn(umd, white, [
    [8.62, 0.02],
    [8.62, -0.085],
    [9.05, -0.085],
    [9.24, 0.02],
  ]);
  for (let s of [-1, 1]) {
    for (let y of [-15, 5]) {
      mesh(
        umd,
        new T.TorusGeometry(0.98, 0.1, 8, 32),
        white,
        30.4 * s,
        y,
        -0.02
      );
      mesh(
        umd,
        new T.CylinderGeometry(0.63, 0.63, 0.1, 24),
        white,
        30.4 * s,
        y,
        -0.05
      ).rotation.x = pi / 2;
    }
    for (let j = 0; j < 4; j++)
      box(umd, white, s * (23.25 + 0.94 * j), -21, -0.055, 0.45, 4, 0.15, 0.07);
  }
  const foil = plastic("Optical layer", 0.16, 0xd3dde6);
  foil.metalness = 0.77;
  turn(disc, foil, [
    [2.1, 0.96],
    [2.1, 2.06],
    [29.88, 2.06],
    [30, 1.97],
    [30, 1],
    [29.86, 0.96],
    [2.1, 0.96],
  ]);
  turn(disc, chrome, [
    [2.06, 0.38],
    [2.06, 1.25],
    [7.49, 1.25],
    [7.49, 0.57],
    [7.18, 0.38],
    [2.06, 0.38],
  ]);
  for (let r of [2.4, 5.6, 7.1, 12.15, 28.7])
    turn(disc, seam, [
      [r - 0.1, 0.97],
      [r + 0.1, 0.97],
      [r + 0.1, r < 8 ? 0.32 : 0.9],
      [r - 0.1, r < 8 ? 0.32 : 0.9],
      [r - 0.1, 0.97],
    ]);
  // Use the measured circular region of the LaunchBox scan as label UVs.

  const windowMat = new T.MeshPhysicalMaterial({
    name: "Clear UMD lens",
    transparent: true,
    opacity: 0.055,
    color: 0xe4e9ef,
    roughness: 0.16,
    clearcoat: 1,
    depthWrite: false,
    ior: 1.49,
  });
  const lens = mesh(umd, new T.CircleGeometry(29.64, 192), windowMat, 0, 0, 4);
  lens.castShadow = false;
  turn(umd, white, [
    [13.75, 3.84],
    [13.75, 4.14],
    [13.99, 4.18],
    [14.19, 4.05],
    [14.19, 3.84],
  ]);

  for (let sign of [-1, 1]) {
    for (let y of [-15, 5]) {
      const pin = mesh(
        umd,
        new T.CylinderGeometry(0.86, 0.86, 0.14, 24),
        seam,
        sign * 30.4,
        y,
        0.04
      );
      pin.rotation.x = pi / 2;
    }
    box(umd, seam, sign * 32.43, -18.2, 1.96, 0.095, 3.19, 1.43);
    box(umd, white, sign * 32.49, -18.2, 2, 0.08, 2.48, 1.06);
  }
  // LaunchBox scans show the whole UMD, shell included, so one print covers it.
  print(umd, "disc", 64.8, 63.85, 0, 0.475, 4.24, 0, {
    finish: "label",
    shape: shifted(outline(0.12), -0.475),
  });
  return {
    kind: "keep",
    root,
    left,
    right,
    lid,
    tray,
    spine,
    disc: umd,
    booklet,
    size: [105, 177, 14],
  };
}
