// All marks are in millimetres. Keep the centre of the art legible.
import { pi, random } from "./kit.js";

// How finely each mark is drawn. Higher numbers look denser and paint slower.
/** Millimetres between two strokes along a worn edge or a crease. */
const EDGE_STEP = 0.16;
const CREASE_STEP = 0.15;
/** Soft layers that shade the dark side of a crease. */
const CREASE_SHADE_LAYERS = 5;
const FLAKE_CHIPS = 145;
const WIPE_HAIRLINES = 27;
const HINGE_FLECKS = 85;
const LABEL_TEAR_STEPS = 30;
const DISC_SCRATCHES = 56;

function wash(x, u, v, w, h, color, angle = 0) {
  x.save();
  x.translate(u, v);
  x.rotate(angle);
  x.scale(w, h);
  const g = x.createRadialGradient(0, 0, 0, 0, 0, 1);
  g.addColorStop(0, color);
  g.addColorStop(1, color.slice(0, 7) + "00");
  x.fillStyle = g;
  x.fillRect(-1, -1, 2, 2);
  x.restore();
}

// A patch of parallel, skipping strokes along the direction of contact.
/** A rubbed patch, made of this many small marks. */
function rub(x, rand, u, v, angle, length, width, marks, strength) {
  x.save();
  x.translate(u, v);
  x.rotate(angle);
  wash(x, 0, 0, length * 0.64, width, "#e0e1d51a");
  for (let i = 0; i < marks; i++) {
    const a = (rand() + rand() - 1) * length * 0.5,
      b = (rand() + rand() - 1) * width,
      l = length * (0.009 + 0.32 * rand() ** 4);
    x.globalAlpha = rand() * strength;
    x.fillStyle = i % 7 ? "#eff1e8" : "#413f3b";
    x.beginPath();
    x.ellipse(
      a,
      b,
      l,
      0.039 + rand() ** 3 * 0.18,
      0.16 * (rand() - 0.5),
      0,
      2 * pi
    );
    x.fill();
  }
  x.restore();
}

// Long worn stretches interrupted by islands of ink and exposed paper fibres.
function rawEdge(x, rand, len, depth, shelf) {
  const phase = rand() * 20;
  for (let i = 0; i < len; i += EDGE_STEP) {
    const corner = Math.exp(-Math.min(i, len - i) / 5),
      wave =
        Math.sin(i * 0.32 + phase) +
        0.62 * Math.cos(i * 0.92) +
        0.29 * Math.sin(i * 3),
      width = depth * (0.29 + 0.34 * wave + corner * 2.45 + rand() * 0.42);
    if (width <= 0) continue;
    x.fillStyle = "#ece3cd58";
    x.fillRect(i, 0, 0.28, width * (1.25 + 0.65 * rand()));
    x.fillStyle = rand() < 0.24 ? "#989183" : "#c8bfaa";
    x.fillRect(i, 0, 0.23, width * (0.52 + 0.52 * rand()));
    x.fillStyle = rand() < 0.72 ? "#fff6dfaf" : "#584c3b9c";
    x.fillRect(
      i,
      rand() * width,
      rand() * (shelf ? 2 : 0.73),
      0.06 + rand() * 0.25
    );
  }
}

// Where a corner has buckled the varnish comes off in flakes.
function flake(x, rand, u, v, angle, size) {
  x.save();
  x.translate(u, v);
  x.rotate(angle);
  x.scale(size, size);
  wash(x, 0, 0, 8, 3, "#e1dbcc7f");
  for (let i = 0; i < FLAKE_CHIPS; i++) {
    const a = (rand() + rand() - 1) * 6,
      b = (rand() + rand() - 1) * 2.1 + 0.26 * Math.sin(a * 2),
      l = 0.05 + rand() ** 3 * 1.15;
    x.fillStyle = ["#857f76", "#cec9b9", "#d9d3c4", "#fcf7e7"][i % 4];
    x.globalAlpha = 0.38 + 0.62 * rand();
    x.beginPath();
    x.ellipse(a, b, l, 0.05 + rand() * 0.28, rand() - 0.5, 0, 2 * pi);
    x.fill();
  }
  x.restore();
}

// A valley and a burnished ridge, with broken ink along the apex.
function crease(x, rand, u, v, dx, dy, arc, scale) {
  x.save();
  x.translate(u, v);
  x.rotate(Math.atan2(dy, dx));
  const len = Math.hypot(dx, dy),
    path = (t) =>
      4 * arc * t * (1 - t) +
      0.19 * Math.sin(12 * t) +
      0.066 * Math.cos(37 * t);
  let skip = 0.4;
  for (let i = 0; i < len; i += CREASE_STEP) {
    if (rand() < 0.12) skip = rand();
    const t = i / len,
      k = Math.sin(pi * t) ** 0.48 * scale,
      y = path(t) + 0.14 * rand();
    for (const [offset, color] of [
      [-1, "#241911"],
      [1, "#fff9e6"],
    ]) {
      x.fillStyle = color;
      for (let j = 0; j < CREASE_SHADE_LAYERS; j++) {
        x.globalAlpha = k * (0.033 + 0.036 * skip);
        x.fillRect(i, y, 0.17, offset * (0.23 + j * 0.46) * k);
      }
    }
    x.globalAlpha = Math.min(1, k * rand() * (0.6 + skip * 1.38));
    x.fillStyle = "#f3ead5";
    x.fillRect(i, y, 0.33, 0.09 + 0.42 * rand() * skip);
  }
  x.restore();
}

function board(x, w, h, rand, heavy, spine, side, back) {
  if (back) {
    x.translate(w, 0);
    x.scale(-1, 1);
  }
  wash(x, 0, 0, w * 1.3, h * 1.13, heavy ? "#f8db9b52" : "#ffeabb1e");
  if (heavy) {
    x.globalCompositeOperation = "multiply";
    wash(x, w * 0.72, 0, w, h * 0.91, "#f5d4908c");
    x.globalCompositeOperation = "source-over";
    wash(x, w * 0.03, h * 0.47, w * 0.21, h * 0.57, "#ecdecd2b");
  }
  wash(x, w * 0.18, h, w, h * 0.5, heavy ? "#ae998933" : "#9274500f");
  for (let i = 0; i < 4; i++) {
    x.save();
    x.translate(i === 1 || i === 2 ? w : 0, i > 1 ? h : 0);
    x.rotate((i * pi) / 2);
    const len = i % 2 ? h : w;
    rawEdge(
      x,
      rand,
      len,
      (heavy ? 1.38 : 0.58) * (i === 2 ? 1.23 : 1),
      i === 2
    );
    if (i === 2 || (heavy && i === 3)) {
      rub(
        x,
        rand,
        len * 0.8,
        1.6,
        -0.035,
        len * 0.34,
        heavy ? 3.8 : 2,
        120,
        0.54
      );
      if (heavy) rub(x, rand, len * 0.19, 2, 0.06, len * 0.22, 2.9, 80, 0.42);
    }
    x.restore();
  }
  flake(x, rand, 1, 2, -0.82, heavy ? 1.28 : 0.61);
  if (spine) {
    crease(x, rand, w + 1, 12, -w * 0.68, -13, -1.3, heavy ? 1 : 0.45);
    if (heavy) crease(x, rand, -1, h - 16, w, 18, 3, 0.87);
    return;
  }
  const span = ((heavy ? 27 : 13) + rand() * 6) * (back ? 0.68 : 1);
  crease(x, rand, -1, span * 0.89, span, -span * 0.94, 1.9, 0.98);
  crease(x, rand, 0, span * 0.7, span * 0.48, -span * 0.77, -0.65, 0.73);
  if (heavy) {
    flake(x, rand, w - 3, h - 2, -0.58, 1.27);
    flake(x, rand, w * 0.26, 0.45, 0.05, 0.75);
    flake(x, rand, 8, h - 0.6, -0.04, 1.3);
    crease(x, rand, -1, span * 0.92, span * 1.38, -span * 0.61, -1.4, 0.62);
    crease(x, rand, w + 1, h - 23, -29, 24, 2.1, 1.05);
    if (!back) crease(x, rand, w - 13, h + 1, 14, -17, -0.85, 0.82);
    crease(x, rand, -1, h - 10, 23, 12, -1.5, 0.76);
    rub(x, rand, 7, 5, -0.6, 11, 5, 195, 0.63);
    rub(x, rand, w - 6, h - 5, -0.4, 14, 4, 85, 0.58);
    rub(x, rand, w * 0.31, h - 3, -0.02, w * 0.28, 4.7, 240, 0.46);
    wash(x, w * 0.29, h - 1, w * 0.39, 12, "#d5bda52e");
  }
  x.save();
  if (side) {
    x.translate(w, 0);
    x.rotate(pi / 2);
  }
  const m = (side ? h : w) * 0.43;
  crease(x, rand, m - 18, -1, 38, 0.4, heavy ? 6 : 4, 0.86);
  if (heavy) flake(x, rand, m + 6, 0.24, -0.1, 1.14);
  if (heavy && !back) crease(x, rand, m - 7, 3, 35, -4, 6, 0.54);
  x.restore();
}

// A hard lid picks up curved wipe marks where it slides past its neighbours.
function wipe(x, rand, u, v, angle, radius, length, strength) {
  x.save();
  x.translate(u, v);
  x.rotate(angle);
  for (let i = 0; i < WIPE_HAIRLINES; i++) {
    const r = radius + (rand() - 0.5) * 5,
      l = length * (0.1 + 0.77 * rand()),
      a = (rand() - 0.5) * length * 0.56,
      y = Math.sqrt(r * r - a * a) - radius,
      g = x.createLinearGradient(a - l / 2, y, a + l / 2, y);
    g.addColorStop(0, "#dee9f300");
    g.addColorStop(0.51, i % 4 ? "#e4f0ff" : "#1d2230");
    g.addColorStop(1, "#dee9f300");
    x.strokeStyle = g;
    x.lineWidth = 0.042 + 0.18 * rand() ** 3;
    x.globalAlpha = strength * rand();
    x.beginPath();
    x.arc(0, -radius, r, pi / 2 - (a + l / 2) / r, pi / 2 - (a - l / 2) / r);
    x.stroke();
  }
  x.restore();
}

function sleeve(x, w, h, rand, heavy, slot, acrylic) {
  const spine = slot === "spine",
    front = slot === "front",
    edge = front ? 0 : w;
  if (heavy) {
    // The spine gets more daylight than the insert on either side of it.
    x.globalCompositeOperation = "multiply";
    wash(x, edge, h * 0.22, w * 1.55, h, "#f5d49386");
    x.globalCompositeOperation = "source-over";
    wash(
      x,
      edge,
      h * 0.15,
      w * (spine ? 2 : 0.82),
      h * 1.3,
      spine ? "#ece1bf54" : "#ede7c938"
    );
  }
  if (!acrylic) {
    for (const u of spine ? [0, w] : [edge]) {
      const dir = u ? -1 : 1;
      wash(x, u, h * 0.18, heavy ? 5 : 2.4, h * 0.83, "#dce9f583");
      for (let i = 0; i < HINGE_FLECKS; i++) {
        const y = rand() * h;
        x.fillStyle = i % 4 ? "#eff7fe40" : "#1721303d";
        x.fillRect(
          u + dir * rand() ** 3 * (heavy ? 2.4 : 1.2),
          y,
          dir * (0.08 + rand() * 0.32),
          rand() ** 2 * (heavy ? 15 : 6)
        );
      }
    }
  }
  if (spine) return;
  const y = (0.51 + rand() * 0.19) * h;
  wash(x, w - edge, y, w * 0.23, 24, heavy ? "#e3e5e947" : "#e3e5e925");
  rub(x, rand, front ? w - 5 : 6, y, -0.94, 17, 7, 60, 0.27);
  if (acrylic) {
    wipe(x, rand, w * 0.81, h * 0.88, -0.61, 43, 35, 0.39);
    wipe(x, rand, w * 0.22, h * 0.08, 0.28, 62, 33, 0.33);
    if (heavy) {
      wipe(x, rand, w * 0.15, h * 0.72, 1.24, 76, 48, 0.37);
      wipe(x, rand, w * 0.79, h * 0.21, -0.8, 53, 40, 0.39);
      wash(x, 12, h * 0.72, 16, 29, "#dce8f51e");
    }
  } else {
    const reach = rand() * w * 0.32;
    rub(x, rand, 9 + reach, 4, -0.14, 25, 4, 101, 0.45);
    wipe(x, rand, w - edge, y + 6, front ? -1.32 : 1.1, 38, 29, 0.26);
    if (heavy) {
      const u = front ? w : 0;
      rub(x, rand, u, y + 3, front ? -1.32 : 1.28, 19, 8, 136, 0.38);
      rub(x, rand, edge, 14, front ? 1.43 : -1.43, 21, 5, 116, 0.42);
      crease(x, rand, u, h - 24, front ? -19 : 21, 25, 2.9, 0.74);
      crease(x, rand, u, h - 22, front ? -31 : 29, 21, -2.2, 0.53);
    }
  }
  if (heavy) {
    const shelf = (0.18 + 0.52 * rand()) * w;
    rub(x, rand, shelf, h - 4, -0.07, w * 0.45, 4, 220, 0.46);
    rub(x, rand, w * 0.85, h - 8, -0.49, 28, 8, 110, 0.36);
    rub(x, rand, w - 9, 10, -0.58, 24, 5, 84, 0.29);
    wash(x, shelf, h - 2, w * 0.53, 20, "#e1e6e531");
  }
}

function label(x, w, h, rand, heavy) {
  wash(x, w, h, w, h, heavy ? "#f4d18c6b" : "#e2ddd127");
  rawEdge(x, rand, w, heavy ? 0.68 : 0.24, false);
  rub(x, rand, w * 0.22, h - 1, -0.075, w * 0.42, h * 0.084, 80, 0.56);
  flake(x, rand, w * 0.14, h - 0.15, -0.06, heavy ? 0.69 : 0.33);
  if (!heavy) return;
  rub(x, rand, w - 3, h * 0.76, -0.86, 12, 4, 105, 0.52);
  // Torn paper and the darker glue line under the upturned corner.
  const a = Math.min(w, h) * 0.23;
  x.translate(w, h);
  wash(x, -a * 0.62, -a * 0.42, a * 1.6, a * 0.68, "#1a1311be", -0.76);
  for (const [shift, color] of [
    [-1, "#271d14b3"],
    [0, "#b1a68b"],
    [0.8, "#ede4cb"],
  ]) {
    x.fillStyle = color;
    x.beginPath();
    x.moveTo(0, 0);
    for (let i = 0; i <= LABEL_TEAR_STEPS; i++) {
      const t = i / LABEL_TEAR_STEPS;
      x.lineTo(-a * t * 1.18, -a * (1 - t) + shift + rand() * 0.85);
    }
    x.fill();
  }
  flake(x, rand, -a * 0.45, -a * 0.47, -0.68, a * 0.13);
}

function disc(x, w, rand, heavy) {
  const r = w / 2;
  x.translate(r, r);
  // The retainer polishes a band around the hub. Fingers catch the rim.
  for (const radius of [8.8, r - 1.6, ...(heavy ? [r - 4.4, 10.1] : [])]) {
    const start = rand() * 6;
    for (let i = 0; i < DISC_SCRATCHES; i++) {
      const a = start + rand() * 4;
      x.strokeStyle = i % 4 ? "#eef6ff74" : "#42354046";
      x.lineWidth = 0.06 + rand() * 0.17;
      x.beginPath();
      x.arc(0, 0, radius + rand() * 0.98, a, a + 0.04 + rand() ** 2 * 0.64);
      x.stroke();
    }
  }
  for (const a of heavy ? [0.54, 2.48, 4.2] : [2.67]) {
    const u = (r - 2) * Math.cos(a),
      v = (r - 2) * Math.sin(a);
    wash(x, u, v, 10, 14, "#e9e9dc3c", a);
    rub(x, rand, u, v, a + 1.34, 10, 3.6, 72, 0.46);
    if (heavy)
      wipe(x, rand, u * 0.86, v * 0.86, a - pi / 2, r * 0.84, r * 0.47, 0.46);
  }
  if (heavy) {
    wash(x, -6, 8, 12, 6, "#e7e9ed37", 0.56);
    wash(x, 6, -8, 10, 4, "#dce8f632", 0.56);
  }
}

export function patina(x, print, wear, platform) {
  const {
      slot,
      finish,
      mm: [w, h],
      face,
      side,
    } = print,
    heavy = wear > 1,
    name = (platform?.short || "") + (face || slot),
    seed = Array.from(name).reduce(
      (n, c) => Math.imul(n, 31) + c.charCodeAt(0),
      67
    ),
    rand = random(seed);
  if (finish === "card")
    board(x, w, h, rand, heavy, slot === "spine", side, slot === "back");
  else if (finish === "film" || (platform?.case === "jewel" && slot !== "disc"))
    sleeve(x, w, h, rand, heavy, slot, finish !== "film");
  else if (finish === "disc") disc(x, w, rand, heavy);
  else if (slot === "label" || slot === "labelTop") label(x, w, h, rand, heavy);
  else if (slot === "cart" || slot === "disc") {
    wash(x, 0, 0, w, h, heavy ? "#e4c3844a" : "#ece1cd1f");
    rub(x, rand, w * 0.8, h * 0.84, -0.36, 16, 5, 85, 0.43);
    if (slot === "disc") {
      wipe(x, rand, w * 0.18, h * 0.28, -1.02, w * 0.39, 19, 0.45);
      if (heavy) {
        wipe(x, rand, w * 0.44, h * 0.87, 0.1, w * 0.41, 28, 0.54);
        wash(x, w * 0.16, h * 0.81, 11, 12, "#d4d0b845");
        rub(x, rand, w * 0.14, h * 0.83, 0.91, 13, 3, 83, 0.39);
      }
    }
  }
}
