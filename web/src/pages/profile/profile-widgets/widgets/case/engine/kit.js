// Shared modelling kit. Every case template is written in millimetres with
// these helpers. The helper names and signatures follow Astra's original
// viewers, so geometry can move between the two without changes.
import * as T from "three";
import { RoundedBoxGeometry } from "three/addons/geometries/RoundedBoxGeometry.js";
import { mergeVertices } from "three/addons/utils/BufferGeometryUtils.js";
import { SVGLoader } from "three/addons/loaders/SVGLoader.js";
import { letters } from "./letters.js";

export { T, mergeVertices, SVGLoader, letters };
export const pi = Math.PI;
export const V = T.Vector3;

// Curves are sized for a widget, not for a macro shot.
const ROUND = 72;

let slots = null;
/** Runs a template and returns what it built plus every print it declared. */
export function collect(build) {
  slots = [];
  const result = build();
  result.prints = slots;
  slots = null;
  return result;
}

export function group(parent, name, x = 0, y = 0, z = 0) {
  const g = new T.Group();
  parent?.add(g);
  g.name = name;
  g.position.set(x, y, z);
  return g;
}
export function mesh(p, g, m, x = 0, y = 0, z = 0, name = m.name) {
  const a = new T.Mesh(g, m);
  a.name = name;
  a.position.set(x, y, z);
  a.castShadow = !m.transparent || m.name === "Spring clip";
  a.receiveShadow = true;
  p.add(a);
  return a;
}
export function box(p, m, x, y, z, w, h, d, r = 0.21) {
  // A radius above half the thinnest side folds the box inside out.
  const radius = Math.min(r, w / 2.02, h / 2.02, d / 2.02);
  return mesh(p, new RoundedBoxGeometry(w, h, d, 1, radius), m, x, y, z);
}
export function plate(p, m, x, y, z, s, d, b = 0.08) {
  return mesh(
    p,
    new T.ExtrudeGeometry(s, {
      depth: d,
      steps: s.userData?.steps || 1,
      bevelThickness: b,
      bevelSize: b,
      bevelSegments: 1,
      curveSegments: 10,
    }),
    m,
    x,
    y,
    z
  );
}
export function rect(w, h, r, x = 0, y = 0) {
  const s = new T.Shape(),
    a = w / 2 - r,
    b = h / 2 - r;
  for (let i = 0; i < 4; i++)
    s.absarc(
      x + (i === 0 || i === 3 ? a : -a),
      y + (i < 2 ? b : -b),
      r,
      (i * pi) / 2,
      ((i + 1) * pi) / 2
    );
  s.closePath();
  return s;
}
export function disk(p, m, x, y, z, r, h) {
  const g = new T.CylinderGeometry(r, r, h, r > 4 ? 48 : 24);
  g.rotateX(pi / 2);
  return mesh(p, g, m, x, y, z);
}
export function turn(p, m, points, segments = 192, start = 0, arc = 2 * pi) {
  const g = new T.LatheGeometry(
    (m.userData.floor ? points : points.slice().reverse()).map(
      (v) => new T.Vector2(...v)
    ),
    Math.min(segments, Math.max(8, Math.ceil((ROUND * arc) / (2 * pi)))),
    start,
    arc
  );
  g.rotateX(pi / 2);
  const { position, uv } = g.attributes;
  for (let i = 0; i < position.count; i++)
    uv.setXY(i, position.getX(i), position.getY(i));
  return mesh(p, g, m);
}
/** Company marks molded into some shells. Empty until loadMolds() is done. */
export const molds = {};
let moldsReady = null;
/** The longest a case waits for its marks, in milliseconds. */
const MOLDS_TIMEOUT = 3000;
/** A shell built without them has plain plastic there, so a failure is fine. */
export function loadMolds(url) {
  if (!url) return Promise.resolve();
  moldsReady ??= fetch(url, { signal: AbortSignal.timeout(MOLDS_TIMEOUT) })
    .then((reply) => {
      if (!reply.ok) throw new Error("Could not load " + url);
      return reply.json();
    })
    .then(({ words, ...marks }) => {
      Object.assign(molds, words, marks);
    })
    .catch(() => {
      moldsReady = null;
    });
  return moldsReady;
}
/** Raised lettering, from letters.js or the molds. Null when it is in neither. */
export function word(p, m, txt, x, y, z, w, h, depth = 0.085) {
  const path = letters[txt] || molds[txt];
  if (!path) return null;
  const { paths } = new SVGLoader().parse(
    '<svg><path d="' + path + '"/></svg>'
  );
  const a = mesh(
    p,
    new T.ExtrudeGeometry(
      paths.flatMap((q) => SVGLoader.createShapes(q)),
      { depth, bevelEnabled: false, curveSegments: 3 }
    ),
    m,
    x,
    y,
    z
  );
  a.geometry.center();
  a.geometry.computeBoundingBox();
  const size = a.geometry.boundingBox.getSize(new V());
  a.scale.set(w / size.x, -h / size.y, 1);
  a.name = txt.slice(0, 24);
  return a;
}

export function texture(n, draw) {
  const c = document.createElement("canvas");
  c.width = c.height = n;
  draw(c.getContext("2d"), n);
  const t = new T.CanvasTexture(c);
  t.wrapS = t.wrapT = T.RepeatWrapping;
  t.anisotropy = 8;
  return t;
}
export const random = (seed) => () =>
  (seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) / 4294967296;

const once = (make) => {
  let value;
  return () => (value ??= make());
};
// Fine random slopes in tangent space. Molded faces use millimetre UVs.
const grain = once(() => {
  const t = texture(256, (c, n) => {
    const im = c.createImageData(n, n),
      rand = random(407),
      r = () => rand() - 0.5;
    for (let i = 0; i < im.data.length; i += 4)
      im.data.set(
        [128 + 55 * (r() + r()), 128 + 55 * (r() + r()), 252, 255],
        i
      );
    c.putImageData(im, 0, 0);
  });
  t.repeat.set(1 / 36, 1 / 36);
  return t;
});
export function plastic(name, roughness, color = 0x17181b, bump = 0) {
  return new T.MeshStandardMaterial({
    name,
    color,
    roughness,
    ...(bump
      ? { normalMap: grain(), normalScale: new T.Vector2(bump, bump) }
      : {}),
  });
}
export const clear = (name, color, opacity, roughness = 0.24, bump = 0) =>
  Object.assign(plastic(name, roughness, color, bump), {
    transparent: true,
    opacity,
    depthWrite: false,
  });

// Uncoated board: pulp clouds and fibres on a wrapping tile.
const pulp = once(() => {
  const t = texture(512, (ctx, n) => {
    const rand = random(23951),
      data = ctx.createImageData(n, n),
      tone = new Float32Array(n * n);
    for (const [cells, strength] of [
      [8, 10],
      [32, 11],
      [128, 18],
    ]) {
      const f = Float32Array.from(
        { length: cells * cells },
        () => rand() - 0.5
      );
      for (let y = 0; y < n; y++) {
        const v = (y * cells) / n,
          t = v % 1,
          row = Math.floor(v) * cells,
          next = (row + cells) % f.length;
        for (let x = 0; x < n; x++) {
          const u = (x * cells) / n,
            a = Math.floor(u),
            b = (a + 1) % cells,
            k = u % 1;
          tone[y * n + x] +=
            strength *
            ((1 - t) * ((1 - k) * f[row + a] + k * f[row + b]) +
              t * ((1 - k) * f[next + a] + k * f[next + b]));
        }
      }
    }
    for (let i = 0; i < tone.length; i++) {
      const v = 205 + tone[i] + (rand() - 0.5) * 20;
      data.data.set([v, v, v, 255], i * 4);
    }
    ctx.putImageData(data, 0, 0);
    ctx.lineCap = "round";
    for (let i = 0; i < 5000; i++) {
      const x = rand() * n,
        y = rand() * n,
        a = rand() * pi,
        len = 1 + 14 * rand() ** 3;
      ctx.strokeStyle = rand() < 0.54 ? "#ffffff" : "#6b675f";
      ctx.globalAlpha = 0.07 + rand() * 0.22;
      ctx.lineWidth = 0.4 + rand();
      ctx.beginPath();
      ctx.moveTo(x, y);
      ctx.lineTo(x + len * Math.cos(a), y + len * Math.sin(a));
      ctx.stroke();
    }
  });
  t.colorSpace = T.SRGBColorSpace;
  return t;
});
export function paperboard(color = 0xd9d5cb) {
  return new T.MeshStandardMaterial({
    name: "Uncoated board",
    map: pulp(),
    color,
    roughness: 0.96,
  });
}

// Projects UVs in local millimetres so grain keeps one physical size.
export function projectGrain(root, test, scale = 1) {
  root.traverse((part) => {
    if (!part.isMesh || !test(part.material)) return;
    if (part.geometry.index) part.geometry = part.geometry.toNonIndexed();
    const { position, normal, uv } = part.geometry.attributes,
      o = part.position;
    for (let i = 0; i < position.count; i += 3) {
      const nx = Math.abs(normal.getX(i)),
        ny = Math.abs(normal.getY(i)),
        nz = Math.abs(normal.getZ(i));
      for (let j = i; j < i + 3; j++) {
        const x = position.getX(j) + o.x,
          y = position.getY(j) + o.y,
          z = position.getZ(j) + o.z;
        uv.setXY(
          j,
          (nx > ny && nx > nz ? z : x) / scale,
          (ny > nx && ny > nz ? z : y) / scale
        );
      }
    }
  });
}

/**
 * Declares a surface that shows game art. `slot` names the picture; the stage
 * fills it later, so one built case can show any game.
 *
 * finish: "film" (clear sleeve), "paper", "card" (carton print), "disc",
 *         "label" (cartridge sticker)
 * shape:  optional Shape; its UVs are laid over w × h
 */
export function print(p, slot, w, h, x, y, z, rot = 0, opt = {}) {
  const { finish = "film", shape, geometry, inner = 8, turnBy = 0 } = opt;
  let g = geometry;
  if (!g && finish === "disc") g = new T.RingGeometry(inner, w / 2, 128);
  else if (!g && shape) {
    g = new T.ShapeGeometry(shape, 16);
    const { position, uv } = g.attributes;
    for (let i = 0; i < position.count; i++)
      uv.setXY(i, 0.5 + position.getX(i) / w, 0.5 + position.getY(i) / h);
  }
  g ??= new T.PlaneGeometry(w, h);
  if (turnBy) {
    // Quarter turns of the picture on the face, counter-clockwise.
    const uv = g.attributes.uv;
    for (let i = 0; i < uv.count; i++) {
      let u = uv.getX(i) - 0.5,
        v = uv.getY(i) - 0.5;
      for (let k = 0; k < (turnBy + 4) % 4; k++) [u, v] = [v, -u];
      uv.setXY(i, u + 0.5, v + 0.5);
    }
  }
  const look = {
    film: { roughness: 0.52, clearcoat: 1, clearcoatRoughness: 0.5 },
    paper: { roughness: 0.66, clearcoat: 0.16, clearcoatRoughness: 0.35 },
    card: { roughness: 0.46, clearcoat: 0.22, clearcoatRoughness: 0.44 },
    label: { roughness: 0.42, clearcoat: 0.25, clearcoatRoughness: 0.4 },
    disc: { roughness: 0.5, clearcoat: 0.8, clearcoatRoughness: 0.2 },
  }[finish];
  const m = new T.MeshPhysicalMaterial({
    name: "Print " + slot,
    polygonOffset: true,
    polygonOffsetUnits: -2,
    polygonOffsetFactor: -1,
    ...look,
  });
  const a = mesh(p, g, m, x, y, z);
  a.rotation.y = rot;
  a.castShadow = false;
  const long = turnBy % 2 ? [h, w] : [w, h];
  slots.push({
    slot,
    finish,
    mm: long,
    material: m,
    crop: opt.crop,
    ...opt.tag,
  });
  return a;
}
