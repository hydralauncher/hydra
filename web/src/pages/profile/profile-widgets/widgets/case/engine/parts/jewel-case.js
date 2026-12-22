// PlayStation jewel case, one disc, black tray.
// Geometry by Astra (ps1-case). Changed here: 120 × 120 front sheet, a wider hinge
// strip, and no second swing tray. European cases are deeper, so depth is a
// parameter.
import {
  T,
  pi,
  V,
  group,
  mesh,
  box,
  plate,
  rect,
  turn,
  plastic,
  print,
} from "../kit.js";

export default function jewelCase({ name, depth = 10.1 }) {
  const root = group(null, name),
    body = group(root, "Case"),
    base = group(body, "Rear jewel box"),
    hinge = group(body, "Lid pivot", -65, 0, 0),
    lid = group(hinge, "Clear cover", 65);
  body.scale.z = depth / 10.1;
  const matte = plastic("Fine stipple", 0.63, 0x16171a, 0.48),
    edge = plastic("Polished rim", 0.26),
    satin = plastic("Spring tabs", 0.39);
  const rim = new T.MeshPhysicalMaterial({
    name: "Polished acrylic",
    color: 0x546574,
    roughness: 0.105,
    transparent: true,
    opacity: 0.44,
    depthWrite: false,
    ior: 1.49,
    clearcoat: 1,
    clearcoatRoughness: 0.06,
    side: T.DoubleSide,
  });
  const sideGlass = rim.clone();
  sideGlass.opacity = 0.12;
  const ridge = plastic("Polished black ribs", 0.24, 0x15161a);
  function clearBox(parent, x, y, z, w, h, d, r = 0.18) {
    const piece = box(parent, rim, x, y, z, w, h, d, r);
    piece.castShadow = false;
    piece.renderOrder = 3;
    return piece;
  }
  function pane(p, x, z, w, h, sign) {
    const acrylic = new T.MeshPhysicalMaterial({
      name: sign > 0 ? "Front acrylic" : "Rear acrylic",
      color: 0xf9fcff,
      ior: 1.49,
      roughness: 0.06,
    });
    // A thin surface keeps the paper under the window sharp.
    acrylic.transparent = true;
    acrylic.opacity = 0.048;
    acrylic.depthWrite = false;
    acrylic.onBeforeCompile = (shader) => {
      shader.fragmentShader = shader.fragmentShader.replace(
        "#include <opaque_fragment>",
        `
  float grazing = pow(1.0 - clamp(dot(normal,geometryViewDir),0.0,1.0),4.0);
  float shine = min(0.52, length(reflectedLight.directSpecular + reflectedLight.indirectSpecular)*0.58);
  // Soft studio strip reflected in the clear plastic.
  vec3 ray = inverseTransformDirection(reflect(-geometryViewDir, normal),viewMatrix);
  float stripe = dot(ray,normalize(vec3(.91,.42,0.)));
  float window = (1.0-smoothstep(.03,.105,abs(stripe+.34))) * smoothstep(.5,.91,abs(ray.z));
  diffuseColor.a += 0.41*grazing + shine + window*.117;
  outgoingLight = outgoingLight*.44 + vec3(.24,.26,.29)*window + (reflectedLight.directSpecular + reflectedLight.indirectSpecular)*1.35;
  #include <opaque_fragment>`
      );
    };
    const panel = box(p, acrylic, x, 0, z, w, h, 0.86, 0.19);
    panel.castShadow = false;
  }
  pane(lid, 5.25, 4.77, 131.3, 124.95, 1);
  pane(base, 0, -4.77, 141.9, 124, -1);
  // The front scan is the 120 × 120 sheet in the lid. Nothing is known about
  // what it looks like inside, so its reverse is plain paper. The rest of the
  // window shows the black hinge strip.
  const pages = plastic("Paper stock", 0.88, 0xd8d5cc);
  box(lid, pages, 5.9, 0, 4.12, 119.8, 119.6, 0.2, 0.05);
  print(lid, "front", 120, 119.8, 5.9, 0, 4.24, 0, {
    finish: "paper",
    tag: { cover: true },
  });
  const inlay = group(base, "Folded inlay");
  box(inlay, pages, 0, 0, -4.13, 139.5, 119.9, 0.2);
  print(inlay, "back", 138.6, 118.5, 0, 0, -4.28, pi, {
    finish: "paper",
    tag: { cover: true },
  });
  for (let s of [-1, 1]) {
    // Both edges of the tray card are printed, and read the same way up.
    print(inlay, "spine", 6.65, 118.5, 69.86 * s, 0, -0.94, (s * pi) / 2, {
      finish: "paper",
    });
    clearBox(base, s * 70.43, 0, -1.03, 1.04, 121.8, 7.12).material = sideGlass;
    clearBox(base, s * 70.65, 0, -3.92, 0.55, 122, 0.78);
    clearBox(base, 0, 61.07 * s, -2.14, 141.8, 0.97, 4.85);
    clearBox(lid, 1, 61.96 * s, 1.3, 139.6, 1.02, 6.86);
    clearBox(lid, 5.3, 60.87 * s, 4.1, 130.9, 0.62, 0.94);
    clearBox(lid, 69.96, 34 * s, 3.32, 1.74, 52, 2.32);
    for (let x of [-47, 51]) {
      // Curved ears that hold the front sheet.
      let tab = new T.Shape();
      tab.moveTo(-6, 0);
      tab.lineTo(6, 0);
      tab.lineTo(6, -1.3);
      tab.bezierCurveTo(6, -5.7, -6, -5.7, -6, -1.3);
      tab.closePath();
      const a = plate(lid, rim, x, 61.44 * s, 2.18, tab, 0.47, 0.12);
      a.scale.y = s;
      a.castShadow = false;
      a.renderOrder = 4;
      clearBox(lid, x, s * 60.87, 3.42, 11.9, 1.34, 2.2);
    }
    for (let x of [-65]) {
      const pin = group(
        base,
        "Pivot pin",
        x,
        s * (x === -65 ? 61.5 : 60.5),
        x === -65 ? 0 : -0.55
      );
      mesh(pin, new T.CylinderGeometry(1.37, 1.37, 1.9, 36), ridge);
      let ring = mesh(pin, new T.TorusGeometry(1.7, 0.35, 8, 36), rim);
      ring.rotation.x = pi / 2;
      ring.castShadow = false;
    }
    for (let i = 0; i < 13; i++)
      clearBox(lid, 69.5, s * (28 + i * 0.92), 4.4, 2.54, 0.34, 1.62, 0.12);
  }
  box(base, satin, -62.3, 0, -0.4, 14.6, 120.4, 7, 0.5);
  for (let i = -44; i <= 44; i++)
    box(base, ridge, -62.3, i * 1.35, 3.12, 14.4, 0.72, 0.6, 0.2);
  for (let x of [-69.4, -55.2]) box(base, edge, x, 0, 3.2, 0.4, 120, 0.57);
  function carrier(p, z) {
    const leaf = group(p, "Disc carrier", 4.45, 0, z),
      depth = 3.46;
    box(leaf, matte, 1.92, 0, -depth / 2, 125.6, 121.2, depth, 0.26);
    const seat = rect(125.4, 121, 0.8, 1.92);
    seat.holes.push(new T.Path().absarc(0, 0, 60.32, 0, pi * 2));
    plate(leaf, satin, 0, 0, 0.02, seat, 1.51, 0.075);
    for (let i = 0; i < 4; i++) {
      const a = pi * 0.5 * i;
      turn(
        leaf,
        edge,
        [
          [60.1, 0],
          [60.1, 1.48],
          [60.27, 1.67],
          [60.6, 1.65],
          [60.7, 0.02],
        ],
        54,
        a + 0.16,
        pi / 2 - 0.32
      );
      for (let j = 0; j < 4; j++) {
        let x = 60.4 - j * 0.84,
          y = 53 - j * 0.84;
        const line = box(
          leaf,
          ridge,
          (i % 2 ? 1 : -1) * x,
          (i < 2 ? 1 : -1) * y,
          1.65,
          10,
          0.35,
          0.28,
          0.13
        );
        line.rotation.z = i === 0 || i === 3 ? pi / 4 : -pi / 4;
      }
    }
    turn(leaf, edge, [
      [54, 0],
      [54, 0.15],
      [54.5, 0.27],
      [57, 0.27],
      [57.34, 0],
    ]);
    turn(leaf, satin, [
      [8.2, 0],
      [8.2, 0.36],
      [9, 0.48],
      [15, 0.48],
      [15.4, 0.03],
    ]);
    // Split rosette with independent sprung teeth and undercut lips.
    for (let i = 0; i < 12; i++) {
      let a = (i * pi) / 6;
      turn(
        leaf,
        edge,
        [
          [3, 0.02],
          [3, 0.38],
          [5.7, 0.64],
          [5.7, 2.63],
          [6, 2.82],
          [6.68, 2.82],
          [7.64, 2.14],
          [7.64, 1.8],
          [7.28, 1.55],
          [7.28, 0.2],
          [8.8, 0.05],
        ],
        9,
        a + 0.043,
        pi / 6 - 0.086
      );
    }
    const disc = group(leaf, "CD", 0, 0, 0.51);
    const black = plastic("Black polycarbonate", 0.15, 0x100b16);
    turn(disc, black, [
      [7.5, 0],
      [7.5, 1.2],
      [59.92, 1.2],
      [60, 1.06],
      [60, 0.09],
      [59.92, 0],
      [7.5, 0],
    ]);
    turn(disc, ridge, [
      [7.6, 0],
      [7.6, 1.26],
      [8.42, 1.26],
      [8.42, 0],
    ]);
    print(disc, "disc", 119.72, 119.72, 0, 0, 1.29, 0, {
      finish: "disc",
      inner: 8,
    });
    return disc;
  }
  const disc = carrier(base, -0.52);
  const bevel = new T.MeshPhysicalMaterial({
    name: "Cut acrylic edge",
    color: 0x303b43,
    roughness: 0.16,
    transparent: true,
    opacity: 0.59,
    depthWrite: false,
    clearcoat: 1,
    clearcoatRoughness: 0.09,
    ior: 1.49,
  });
  const glint = new T.MeshStandardMaterial({
    name: "Edge highlight",
    color: 0xbfc6ce,
    roughness: 0.2,
    metalness: 0.5,
  });
  function seam(p, x, y, z, w, h, d, m = bevel) {
    let a = box(p, m, x, y, z, w, h, d, 0.08);
    a.renderOrder = 4;
    a.castShadow = false;
  }
  for (const s of [-1, 1]) {
    for (const [p, x, w, z] of [
      [lid, 5.25, 131, 5.18],
      [base, 0, 141, -5.18],
    ]) {
      seam(p, x, 61.97 * s, z, w, 0.83, 0.21);
      seam(p, x, 60.68 * s, z, w, 0.59, 0.22);
      seam(p, x, 61.55 * s, z, w, 0.14, 0.23, glint);
      for (let sign of [-1, 1])
        seam(p, x + sign * (w / 2 - 0.48), 0, z, 0.47, 123.7, 0.24);
    }
    seam(lid, 5.25, s * 61.5, 4.27, 130.9, 1.79, 0.28);
    seam(base, 0, s * 61, -4.28, 141, 1.72, 0.27);
    seam(lid, 5.25, s * 61.85, -1.98, 130.9, 0.7, 0.25);
    seam(lid, 69.7, 34 * s, 4.24, 2.38, 52, 0.36);
    for (let x of [-47, 51]) {
      seam(lid, x, s * 60.7, 2.06, 11.31, 0.45, 0.28);
      seam(lid, x, s * 60.3, 2.04, 10.94, 0.17, 0.23, glint);
      let arc = new T.CatmullRomCurve3(
        Array.from(
          { length: 31 },
          (_, i) =>
            new V(
              x + 5.9 * Math.cos((pi * i) / 30),
              s * (60.3 - 3.27 * Math.sin((pi * i) / 30)),
              2.03
            )
        )
      );
      mesh(
        lid,
        new T.TubeGeometry(arc, 30, 0.135, 6, false),
        glint
      ).castShadow = false;
    }
    for (let j = 0; j < 2; j++) {
      let x = j ? -58.6 : 68.5;
      seam(lid, x, s * 49, 3.54, 1.5, 7, 1.75);
      seam(lid, x, s * 49, 2.59, 2.68, 6.9, 0.41, glint);
    }
    for (let i = 0; i < 13; i++)
      seam(lid, 69.6, s * (28 + i * 0.92), 5.24, 2.3, 0.27, 0.11, glint);
  }
  return {
    kind: "jewel",
    root,
    hinge,
    lid,
    base,
    disc,
    size: [142, 125, depth],
  };
}
