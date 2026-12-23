import { T, mesh, clear, V } from "./kit.js";

// Grid of a loose sleeve. A finer grid ripples more smoothly and costs triangles.
const SLEEVE_COLUMNS = 48;
const SLEEVE_ROWS = 28;

// Positions are relative to the moving part after the stage bakes the meshes.
function surface(material, key, uniforms, code) {
  const prior = material.onBeforeCompile,
    base = material.customProgramCacheKey();
  material.customProgramCacheKey = () => key + base;
  material.onBeforeCompile = function (shader, renderer) {
    prior.call(this, shader, renderer);
    let declarations = "varying vec3 vPart;\n";
    for (const [name, value] of Object.entries(uniforms)) {
      shader.uniforms[name] = { value };
      declarations +=
        "uniform " +
        (typeof value === "number" ? "float" : "vec3") +
        " " +
        name +
        ";\n";
    }
    shader.vertexShader =
      "varying vec3 vPart;\n" +
      shader.vertexShader.replace(
        "#include <begin_vertex>",
        "#include <begin_vertex>\n vPart = position;"
      );
    shader.fragmentShader =
      declarations +
      `
      float grit(vec2 p) {
        vec3 q = fract(vec3(floor(p).xyx) * .1031);
        q += dot(q, q.yzx + 33.33);
        return fract((q.x + q.y) * q.z);
      }
      float spot(vec2 p) { return exp(-dot(p,p)); }
    ` +
      shader.fragmentShader.replace(
        "#include <roughnessmap_fragment>",
        "#include <roughnessmap_fragment>\n" + code
      );
  };
}

export function ageCart(pak, type, wear) {
  const [w, h] = pak.size,
    heavy = wear === 2,
    warm = { snes: 1, gb: 0.88, nes: 0.83, n64: 0.32, gba: 0 }[type],
    seen = new Set();
  pak.root.traverse((part) => {
    if (!part.isMesh) return;
    const m = part.material;
    if (m.name === "Print label") {
      // Split long triangles first so only the loose corner leaves the recess.
      part.geometry.computeBoundingBox();
      const bounds = part.geometry.boundingBox,
        size = bounds.getSize(new V()),
        curl = Math.min(size.x, size.y) * (heavy ? 0.23 : 0.12),
        fold = new T.Plane(
          new V(-1 / 1.18, 1, 0),
          bounds.max.x / 1.18 - bounds.min.y - curl
        );
      slice(part, fold, true);
      const g = part.geometry,
        pos = g.attributes.position,
        p = new V();
      for (let i = 0; i < pos.count; i++) {
        const t = Math.max(
          0,
          -fold.distanceToPoint(p.fromBufferAttribute(pos, i)) / curl
        );
        pos.setXYZ(
          i,
          p.x - 0.54 * t,
          p.y + 0.71 * t,
          p.z + t * (heavy ? 2 : 0.68)
        );
      }
      g.computeVertexNormals();
      m.side = T.DoubleSide;
    }
    if (
      seen.has(m) ||
      !/ABS|Shell|ribs|Joint|Recess|Seam|shadow|grip|mold edge|Edges/.test(
        m.name
      )
    )
      return;
    seen.add(m);
    if (/Joint|Recess|Seam|shadow|joint/.test(m.name))
      m.color.multiplyScalar(heavy ? 0.38 : 0.68);
    surface(
      m,
      "abs",
      {
        extent: new V(w / 2, h / 2, warm * (1 - m.color.getHSL({}).s)),
        used: heavy ? 1 : 0.38,
        ribs: type === "nes" ? 1 : type === "snes" ? 2 : type === "n64" ? 3 : 0,
      },
      `
      vec2 p = vPart.xy, q = p / extent.xy;
      float grain = grit(p * 4.);
      float slots = 0.;
      if (ribs == 1. && abs(p.x+28.)<13. && p.y > -52.)
        slots = smoothstep(.32,.5,abs(fract((p.y-65.62)/2.51+.5)-.5));
      if (ribs == 2. && abs(p.x)>46. && p.y > -38.)
        slots = smoothstep(.40,.5,abs(fract((p.y-33.08)/13.96+.5)-.5));
      if (ribs == 3.) slots = 1.-smoothstep(.42,1.8,abs(abs(p.x)-34.77));
      float edge = min(extent.x-abs(p.x),extent.y-abs(p.y));
      float grip = spot((abs(q)-vec2(.92,.74))*vec2(4.,3.));
      float polish = smoothstep(.1,.8,grip)*(.2+.8*grain);
      float sun = used*(.56+.22*q.y+.16*sin(q.x*4.)+.09*grain);
      diffuseColor.rgb *= mix(vec3(1.),vec3(1.17,.94,.46),sun*extent.z);
      diffuseColor.rgb *= 1.-slots*used*(.43+.28*grain);
      float rail = smoothstep(.73,.97,abs(q.x))*smoothstep(.16,.88,-q.y);
      float streak = grit(vec2(p.x*3.,floor(p.y*.13)));
      diffuseColor.rgb += used*(.058*polish + .19*(1.-smoothstep(.1,1.24,abs(edge)))*grain);
      diffuseColor.rgb += used*rail*max(0.,streak-.57)*.25;
      if (used>.5) diffuseColor.rgb *= 1.-.19*grip*(.55+.45*grain);
      roughnessFactor = mix(roughnessFactor,.31,polish*used);
    `
    );
  });
}

// Trim a knocked corner, interpolating the original normals and UVs at the cut.
function chip(panel, plane) {
  panel.updateWorldMatrix(true, true);
  const inverse = panel.matrixWorld.clone().invert();
  panel.traverse((part) => {
    if (!part.isMesh || part.material.name.startsWith("Print")) return;
    const m = inverse.clone().multiply(part.matrixWorld);
    slice(part, plane.clone().applyMatrix4(m.invert()));
  });
}

function slice(part, cut, keepBoth = false) {
  const g = part.geometry,
    { position, normal, uv } = g.attributes;
  const distance = [],
    p = new V();
  for (let i = 0; i < position.count; i++)
    distance.push(cut.distanceToPoint(p.fromBufferAttribute(position, i)));
  if (distance.every((d) => d >= 0)) return;
  if (distance.every((d) => d <= 0)) {
    part.visible = false;
    return;
  }
  const points = [],
    indices = g.index?.array || distance.map((_, i) => i);
  for (let i = 0; i < indices.length; i += 3) {
    face(i, 1);
    if (keepBoth) face(i, -1);
  }
  function face(i, side) {
    const polygon = [];
    for (let j = 0; j < 3; j++) {
      const a = indices[i + j],
        b = indices[i + ((j + 1) % 3)],
        da = side * distance[a],
        db = side * distance[b];
      if (da >= 0) polygon.push([a, a, 0]);
      if (da * db < 0) polygon.push([a, b, da / (da - db)]);
    }
    for (let j = 2; j < polygon.length; j++)
      points.push(polygon[0], polygon[j - 1], polygon[j]);
  }
  part.geometry = new T.BufferGeometry();
  for (const [key, attr] of Object.entries({ position, normal, uv })) {
    const n = attr.itemSize,
      values = [];
    for (const [a, b, t] of points)
      for (let j = 0; j < n; j++)
        values.push(
          T.MathUtils.lerp(attr.array[n * a + j], attr.array[n * b + j], t)
        );
    part.geometry.setAttribute(key, new T.Float32BufferAttribute(values, n));
  }
  g.dispose();
}

function facets(parent, material, vertices, order) {
  const g = new T.BufferGeometry();
  g.setAttribute("position", new T.Float32BufferAttribute(vertices.flat(), 3));
  g.setAttribute(
    "uv",
    new T.BufferAttribute(new Float32Array(vertices.length * 2), 2)
  );
  g.computeVertexNormals();
  material.side = T.DoubleSide;
  material.forceSinglePass = true;
  const a = mesh(parent, g, material);
  a.renderOrder = order;
  a.castShadow = false;
  return a;
}

// The open lip catches on the corner of the insert and rolls back on itself.
function nick(part, x, y, seed) {
  const curl = clear("Lifted film", 0xc3d3de, 0.26, 0.21),
    weld = clear("Torn weld", 0xe9f1fb, 0.76, 0.2),
    shade = clear("Fold shadow", 0x151825, 0.46, 0.56),
    lip = [],
    ridge = [],
    shadow = [];
  const path = [
    [-9, 0, 0.7],
    [-5, 0.5, 1.3],
    [-3, 1.5, 2.4],
    [-1.3, 1.7, 3.3],
    [0, 2.1, 3.5],
    [0.4, 3.6, 3.1],
    [1.5, 4.4, 2.9],
    [1.25, 4.9, 3],
    [2.4, 7.6, 2.4],
    [2.5, 8, 2.6],
    [3.3, 11, 1.3],
    [2.7, 13.2, 0.95],
  ];
  let prev;
  for (const [u, v, z] of path) {
    const a = x + u + v * (seed - 0.45) * 0.66,
      b = y - v,
      reach = Math.min(1, (z - 0.6) / 2),
      row = [
        [a - 7 * reach, b + 2.8 * reach, 0.99],
        [a, b, z],
        [a + reach * 0.43, b + 0.18, z - 0.24],
        [a + 1.65 * reach, b - 0.6, 1.1],
      ];
    if (prev)
      [lip, ridge, shadow].forEach((list, i) => {
        list.push(
          prev[i],
          row[i],
          row[i + 1],
          prev[i],
          row[i + 1],
          prev[i + 1]
        );
      });
    prev = row;
  }
  facets(part, curl, lip, 3);
  facets(part, shade, shadow, 2);
  facets(part, weld, ridge, 4);
}

// A loose sleeve bunches against the welds.
function sleeve(part, front, heavy, seed) {
  const m = part.material,
    { width: w, height: h } = part.geometry.parameters,
    g = new T.PlaneGeometry(w, h, SLEEVE_COLUMNS, SLEEVE_ROWS),
    { uv, position } = g.attributes;
  part.geometry.dispose();
  part.geometry = g;
  const tear = 10 + seed * 18;
  for (let i = 0; i < position.count; i++) {
    const u = uv.getX(i),
      x = u * w,
      y = (1 - uv.getY(i)) * h,
      d = Math.min(y, h - y),
      wave =
        Math.sin(0.32 * x + 0.13 * y + seed * 7) +
        0.48 * Math.sin(0.49 * x - y * 0.25),
      edge = Math.exp(-d / 12) * (0.2 + 0.8 * Math.cos(u * 3.8) ** 2),
      slack = 0.56 + 0.23 * wave + 0.18 * Math.sin(x * 0.2 + y * 0.13),
      split = front && heavy ? Math.exp(-(((x - tear) / 5) ** 2) - y / 6) : 0,
      pinch = Math.exp(-(front ? w - x : x) / 7 - (y / h - 0.6) ** 2 * 55);
    position.setZ(
      i,
      (0.06 + edge * slack + 0.05 * Math.sin(0.08 * y + u * 10)) *
        (heavy ? 1.1 : 0.6) +
        0.51 * split +
        pinch * (heavy ? 1 + 0.68 * wave : 0.34)
    );
    position.setY(
      i,
      position.getY(i) + edge * wave * (heavy ? 0.21 : 0.06) - split * 0.64
    );
  }
  g.computeVertexNormals();
  m.clearcoatRoughness = heavy ? 0.39 : 0.32;
  surface(
    m,
    "loose sleeve",
    { used: heavy ? 1 : 0.55, phase: seed, face: front ? 1 : 0 },
    `
    #ifdef USE_MAP
    vec2 p = vMapUv;
    float contact = spot((p - vec2(.04+.92*face,.4))*vec2(6.,5.)) +
      spot((p - vec2(.18,.93))*vec2(3.2,9.)) + spot((p-vec2(.55,.02))*vec2(2.,11.));
    float haze = used * contact * (.63+.22*grit(p*560.)+.15*grit(p*180.));
    roughnessFactor = .45 + .39*haze;
    float glint = pow(max(0.,1.-abs(dot(normalize(vNormal),normalize(vViewPosition)))),2.);
    diffuseColor.rgb += haze*(vec3(.038,.046,.057)+.21*glint);
    vec2 ends = min(p,1.-p);
    float fold = ends.y + .006*sin(22.*p.x+phase*14.+p.y) + .009*sin(11.*p.x-3.*phase+2.*p.y);
    float ridge = exp(-abs(fold-.014)*355.) + .5*exp(-abs(fold-.022)*254.);
    float roll = pow(.5+.5*sin(p.x*39.+phase+sin(p.x*29.)+fold*13.),4.);
    float pressure = (1.-smoothstep(.07,.44,ends.x)) * exp(-ends.y*19.);
    diffuseColor.rgb += used*pressure*(ridge*.23 + .117*roll);
    diffuseColor.rgb *= 1.-pressure*used*.49*exp(-abs(fold-.009)*312.);
    if (used>.7) {
      float pull = abs(face-p.x) + .016*sin(18.*p.y+phase) - .019;
      float crease = spot(vec2(pull*187.,(p.y-.39)*7.));
      diffuseColor.rgb += .14*crease;
      diffuseColor.rgb *= 1.-.33*spot(vec2((pull-.009)*91.,(p.y-.39)*6.));
    }
    #endif
  `
  );
  if (front && heavy) nick(part, tear - w / 2, h / 2, seed);
}

export function ageCase(shell, type, wear) {
  const heavy = wear === 2,
    jewel = type === "jewel",
    [w, h] = shell.size,
    seen = new Set(),
    seed = {
      ps2: 0.23,
      gamecube: 0.82,
      ps3: 0.48,
      ps4: 0.08,
      wii: 0.7,
      psp: 0.35,
    }[type],
    white = type === "wii",
    blue = type === "ps4",
    cloudy = type === "ps3" || type === "psp";
  if (heavy && !jewel) {
    const x = -w / 2,
      y = -h / 2;
    chip(shell.lid, new T.Plane(new V(1, 1, 0), (w + h) / 2 - 5.1).normalize());
    const broken = clear(
        "Fracture",
        white ? 0xb9a78b : blue ? 0x7ebbed : 0xb7bdbe,
        0.74,
        0.6
      ),
      a = [x + 0.16, y + 5, -1],
      b = [x + 5, y + 0.16, -1],
      c = [x + 1, y + 4.1, 5.6],
      d = [x + 4.1, y + 1, 5.6],
      e = [x + 2.9, y + 2.6, 0.6];
    facets(
      shell.lid,
      broken,
      [
        a,
        b,
        e,
        b,
        d,
        e,
        d,
        c,
        e,
        c,
        a,
        e,
        a,
        [x + 0.22, y + 9, -1.03],
        [x + 0.98, y + 4.9, -1.03],
      ],
      3
    );
  }
  shell.root.traverse((part) => {
    if (!part.isMesh) return;
    const m = part.material;
    if (!jewel && (m.name === "Print front" || m.name === "Print back")) {
      sleeve(
        part,
        m.name === "Print front",
        heavy,
        seed + (m.name === "Print back" ? 1.4 : 0)
      );
      return;
    }
    if (
      seen.has(m) ||
      !/rim|stipple|tabs|polypropylene|ribs|return|clip|edge|acrylic|Reinforcement|Sleeve seam|Molded edges/i.test(
        m.name
      )
    )
      return;
    seen.add(m);
    if (white) m.color.multiply(new T.Color(heavy ? 0xf8edcc : 0xfff9ec));
    if (blue) m.color.lerp(new T.Color(0x7394cf), heavy ? 0.23 : 0.05);
    if (cloudy && m.transparent)
      m.opacity = Math.min(0.86, m.opacity + (heavy ? 0.16 : 0.045));
    if (cloudy) m.color.lerp(new T.Color(0xdcd5bb), heavy ? 0.36 : 0.11);
    if (jewel && m.transparent)
      m.opacity = Math.min(0.9, m.opacity + (heavy ? 0.089 : 0.024));
    const tone = white
      ? 0x998365
      : blue
        ? 0x95c6fb
        : cloudy
          ? 0xf0edde
          : 0xbfc6ce;
    surface(
      m,
      "resin",
      {
        bounds: new V(w, h / 2, jewel ? 1 : 0),
        used: heavy ? 1 : 0.44,
        chalk: new T.Color(tone),
      },
      `
      vec2 p = abs(vPart.xy);
      float edge = min(bounds.x-p.x,bounds.y-p.y);
      float hinge = min(p.x,abs(p.x-6.92));
      float corner = spot((p-vec2(bounds.x,bounds.y))/vec2(10.,7.));
      if (bounds.z > .5) {
        edge = min(abs(71.-p.x),min(136.-p.x,62.5-p.y));
        hinge = 8.;
        corner = spot(vec2((136.-p.x)/9.,(62.-p.y)/6.));
      }
      float grain = grit(vPart.xy*4.8 + vPart.zz);
      float speck = .55*grain + .45*grit(vPart.xy*1.3);
      float end = smoothstep(.49,1.,p.y/bounds.y);
      float fold = (1.-smoothstep(.15,1.58,hinge))*(.2+.65*end);
      float high = (1.-smoothstep(.18,3.,edge)) *
        (.033 + .092*end + .64*corner + .46*spot(vec2((p.x-12.)/8.,(p.y-bounds.y)/3.)));
      float scrape = used*(fold + high)*(.11 + speck*speck);
      float latch = spot(vec2((bounds.x-p.x)/6.,(vPart.y+15.)/22.));
      scrape += used*latch*(.058+.14*grain);
      if (bounds.z > .5) scrape *= .48;
      diffuseColor.rgb = mix(diffuseColor.rgb,chalk,min(.87,scrape));
      float stress = (1.-smoothstep(.05,.46,hinge))*end*used;
      diffuseColor.rgb += vec3(.24,.25,.26)*stress*(.45+.55*speck);
      roughnessFactor = min(.93,roughnessFactor + .25*scrape);
    `
    );
  });
}
