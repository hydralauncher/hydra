// Turns raw scans into the pictures a case needs: trims, turns, crops, draws
// missing spines, and adds shelf wear.
import { random, pi } from "./kit.js";

const surface = (w, h) => {
  const c = document.createElement("canvas");
  c.width = Math.max(1, Math.round(w));
  c.height = Math.max(1, Math.round(h));
  return c;
};
const pen = (c) => c.getContext("2d", { willReadFrequently: true });

export function loadImage(url) {
  return new Promise((done, fail) => {
    const i = new Image();
    i.crossOrigin = "anonymous";
    i.decoding = "async";
    i.onload = () => done(i);
    i.onerror = () => fail(new Error("Could not load " + url));
    i.src = url;
  });
}

/**
 * Finds the object in a disc or cartridge scan. Most have a transparent
 * background; some sit on flat white or black.
 */
export function mask(image, n = 256) {
  const k = n / Math.max(image.width, image.height),
    w = Math.max(2, Math.round(image.width * k)),
    h = Math.max(2, Math.round(image.height * k)),
    c = surface(w, h),
    x = pen(c);
  x.drawImage(image, 0, 0, w, h);
  const { data } = x.getImageData(0, 0, w, h),
    on = new Uint8Array(w * h).fill(1);
  let holes = 0;
  for (let i = 0; i < w * h; i++)
    if (data[i * 4 + 3] < 110) {
      on[i] = 0;
      holes++;
    }
  if (holes < w * h * 0.004) {
    // Opaque scan: flood the flat color in from the corners.
    const at = (i) => [data[i * 4], data[i * 4 + 1], data[i * 4 + 2]],
      corners = [0, w - 1, (h - 1) * w, h * w - 1],
      far = (a, b) =>
        Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]) + Math.abs(a[2] - b[2]);
    for (const start of corners) {
      const base = at(start),
        flat = Math.max(...base) - Math.min(...base) < 22,
        extreme = base[0] > 225 || base[0] < 14;
      if (!flat || !extreme) continue;
      const queue = [start];
      while (queue.length) {
        const i = queue.pop();
        if (!on[i] || far(at(i), base) > 42) continue;
        on[i] = 0;
        const px = i % w;
        if (px) queue.push(i - 1);
        if (px < w - 1) queue.push(i + 1);
        if (i >= w) queue.push(i - w);
        if (i < w * (h - 1)) queue.push(i + w);
      }
    }
  }
  let [x0, y0, x1, y1] = [w, h, 0, 0];
  for (let i = 0; i < w * h; i++)
    if (on[i]) {
      const u = i % w,
        v = (i / w) | 0;
      x0 = Math.min(x0, u);
      x1 = Math.max(x1, u + 1);
      y0 = Math.min(y0, v);
      y1 = Math.max(y1, v + 1);
    }
  if (x1 <= x0 || y1 <= y0) [x0, y0, x1, y1] = [0, 0, w, h];
  return {
    on,
    w,
    h,
    box: [x0 / k, y0 / k, (x1 - x0) / k, (y1 - y0) / k],
    cells: [x0, y0, x1 - x0, y1 - y0],
    data,
  };
}

/** Walks the edge of a mask and returns a simplified outline, unit square. */
export function outline(m) {
  const { on, w, h, cells } = m,
    at = (x, y) => x >= 0 && y >= 0 && x < w && y < h && on[y * w + x] === 1;
  let start = -1;
  for (let i = 0; i < w * h && start < 0; i++) if (on[i]) start = i;
  if (start < 0) return null;
  const dirs = [
      [1, 0],
      [1, 1],
      [0, 1],
      [-1, 1],
      [-1, 0],
      [-1, -1],
      [0, -1],
      [1, -1],
    ],
    path = [];
  let x = start % w,
    y = (start / w) | 0,
    from = 6;
  const sx = x,
    sy = y;
  for (let guard = 0; guard < w * h; guard++) {
    path.push([x + 0.5, y + 0.5]);
    let moved = false;
    for (let j = 0; j < 8; j++) {
      const k = (from + j) % 8;
      if (at(x + dirs[k][0], y + dirs[k][1])) {
        x += dirs[k][0];
        y += dirs[k][1];
        from = (k + 6) % 8;
        moved = true;
        break;
      }
    }
    if (!moved || (x === sx && y === sy)) break;
  }
  const simple = (pts, eps) => {
    if (pts.length < 3) return pts;
    const [a, b] = [pts[0], pts[pts.length - 1]],
      len = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
    let far = 0,
      index = 0;
    pts.forEach((p, i) => {
      const away =
        len === 1 && a[0] === b[0]
          ? Math.hypot(p[0] - a[0], p[1] - a[1])
          : Math.abs(
              (b[0] - a[0]) * (a[1] - p[1]) - (a[0] - p[0]) * (b[1] - a[1])
            ) / len;
      if (away > far) [far, index] = [away, i];
    });
    return far > eps
      ? [
          ...simple(pts.slice(0, index + 1), eps).slice(0, -1),
          ...simple(pts.slice(index), eps),
        ]
      : [a, b];
  };
  const half = path.length >> 1,
    loop = [
      ...simple(path.slice(0, half + 1), 0.9).slice(0, -1),
      ...simple(path.slice(half), 0.9),
    ],
    [cx, cy, cw, ch] = cells;
  return loop.map(([px, py]) => [
    Math.min(1, Math.max(0, (px - cx) / cw)) - 0.5,
    0.5 - Math.min(1, Math.max(0, (py - cy) / ch)),
  ]);
}

/** The typical color inside a fraction of the picture, ignoring print. */
export function swatch(m, [fx, fy, fw, fh]) {
  const [cx, cy, cw, ch] = m.cells,
    seen = [];
  for (let y = 0; y < 12; y++)
    for (let x = 0; x < 12; x++) {
      const u = Math.min(m.w - 1, Math.round(cx + (fx + (fw * x) / 11) * cw)),
        v = Math.min(m.h - 1, Math.round(cy + (fy + (fh * y) / 11) * ch)),
        i = v * m.w + u;
      if (m.on[i])
        seen.push([m.data[i * 4], m.data[i * 4 + 1], m.data[i * 4 + 2]]);
    }
  if (!seen.length) return "#8d8b90";
  const mid = (k) =>
    seen.map((p) => p[k]).sort((a, b) => a - b)[seen.length >> 1];
  return (
    "#" + [0, 1, 2].map((k) => mid(k).toString(16).padStart(2, "0")).join("")
  );
}

function edgeColor(image) {
  const c = surface(8, 32),
    x = pen(c);
  x.drawImage(
    image,
    image.width * 0.02,
    0,
    image.width * 0.05,
    image.height,
    0,
    0,
    8,
    32
  );
  const { data } = x.getImageData(0, 0, 8, 32),
    n = data.length / 4,
    sum = [0, 0, 0];
  for (let i = 0; i < data.length; i++) if (i % 4 < 3) sum[i % 4] += data[i];
  return sum.map((v) => Math.round((v / n) * 0.82));
}

/** Upright spine, read top to bottom. Scans lying on their side are turned. */
export function upright(image) {
  if (image.width <= image.height) return image;
  const c = surface(image.height, image.width),
    x = pen(c);
  x.translate(c.width, 0);
  x.rotate(pi / 2);
  x.drawImage(image, 0, 0);
  return c;
}

/**
 * The strongest color in the art, right of the console strip. Game Boy spines
 * take the color of the picture, not the silver of the strip.
 */
function artColor(image) {
  const n = 48,
    c = surface(n, n),
    x = pen(c);
  x.drawImage(
    image,
    image.width * 0.24,
    image.height * 0.06,
    image.width * 0.72,
    image.height * 0.86,
    0,
    0,
    n,
    n
  );
  const { data } = x.getImageData(0, 0, n, n),
    bins = new Map();
  for (let i = 0; i < data.length; i += 4) {
    const [r, g, b] = [data[i], data[i + 1], data[i + 2]],
      hi = Math.max(r, g, b),
      lo = Math.min(r, g, b),
      key = ((r >> 5) << 6) | ((g >> 5) << 3) | (b >> 5),
      // Near white and near black are lettering and outlines more than ground.
      weight = 0.15 + (hi ? (hi - lo) / hi : 0) * Math.min(1, hi / 110),
      bin = bins.get(key) || [0, 0, 0, 0];
    bin[0] += weight;
    bin[1] += r * weight;
    bin[2] += g * weight;
    bin[3] += b * weight;
    bins.set(key, bin);
  }
  const [sum, r, g, b] = [...bins.values()].sort((a, b) => b[0] - a[0])[0];
  return [r, g, b].map((v) => Math.round(v / sum));
}

/**
 * Draws a spine for a game that has no spine scan: cover color, the platform's
 * own mark taken from a real spine, and the game's logo.
 */
export function drawSpine({ front, logo, mark, rule, mm: [w, h], title }) {
  const k = 1400 / h,
    c = surface(w * k, h * k),
    x = pen(c),
    sampled = rule.ground === "edge" || rule.ground === "art",
    rgb = rule.ground === "art" ? artColor(front) : edgeColor(front),
    ground = sampled ? `rgb(${rgb})` : rule.ground;
  x.fillStyle = ground;
  x.fillRect(0, 0, c.width, c.height);
  let top = c.height * 0.05,
    bottom = c.height * 0.95;
  if (mark && rule.mark) {
    const [, a, b, inset = 0] = rule.mark,
      pad = inset * c.width,
      mw = c.width - pad * 2,
      mh = Math.min((b - a) * c.height, (mw * mark.height) / mark.width);
    const y = a < 0.5 ? a * c.height : b * c.height - mh;
    x.drawImage(mark, pad, y, mw, mh);
    if (a < 0.5) top = y + mh + c.height * 0.03;
    else bottom = y - c.height * 0.03;
  }
  x.save();
  x.translate(c.width / 2, (top + bottom) / 2);
  x.rotate(pi / 2);
  const long = (bottom - top) * 0.82,
    tall = c.width * 0.74;
  if (logo) {
    const s = Math.min(long / logo.width, tall / logo.height);
    x.drawImage(
      logo,
      (-logo.width * s) / 2,
      (-logo.height * s) / 2,
      logo.width * s,
      logo.height * s
    );
  } else {
    const light = sampled ? rgb[0] + rgb[1] + rgb[2] > 400 : rule.ground > "#8";
    x.fillStyle = light ? "#141414" : "#f3f3f0";
    x.textAlign = "center";
    x.textBaseline = "middle";
    let size = tall * 0.5;
    x.font = `600 ${size}px sans-serif`;
    const wide = x.measureText(title).width;
    if (wide > long) x.font = `600 ${(size * long) / wide}px sans-serif`;
    x.fillText(title, 0, 0);
  }
  x.restore();
  return c;
}

const scuffs = new Map();
/** Fine scratches on a clear sleeve. One sheet per size, reused by all games. */
function filmWear(w, h, heavy) {
  const key = [w, h, heavy].join();
  if (scuffs.has(key)) return scuffs.get(key);
  const k = 6,
    c = surface(w * k, h * k),
    x = pen(c),
    rand = random(3421 + Math.round(w * 7 + h));
  x.scale(k, k);
  x.lineCap = "round";
  const line = (px, py, a, len, width, strength) => {
    x.save();
    x.translate(px, py);
    x.rotate(a);
    const fade = x.createLinearGradient(-len / 2, 0, len / 2, 0);
    fade.addColorStop(0, "rgba(239,242,242,0)");
    fade.addColorStop(0.5, `rgba(239,242,242,${strength})`);
    fade.addColorStop(1, "rgba(239,242,242,0)");
    x.strokeStyle = fade;
    x.lineWidth = width;
    x.beginPath();
    x.moveTo(-len / 2, 0);
    x.quadraticCurveTo(0, rand() * 1.5 - 0.7, len / 2, 0);
    x.stroke();
    x.restore();
  };
  for (let i = 0; i < w * (heavy ? 1.1 : 0.4); i++) {
    const edge = i % 3 === 0;
    line(
      w * rand(),
      edge ? (rand() < 0.5 ? rand() * 10 : h - rand() * 10) : h * rand(),
      edge ? rand() * 0.6 - 0.3 : rand() * pi,
      4 + (heavy ? 56 : 30) * rand() ** 2,
      0.1 + rand() * (heavy ? 0.4 : 0.22),
      heavy ? 0.6 : 0.4
    );
  }
  x.fillStyle = "#ece7da";
  for (let i = 0; i < w * (heavy ? 5 : 1.6); i++) {
    x.globalAlpha = 0.08 + 0.3 * rand();
    x.beginPath();
    x.arc(
      rand() * w,
      rand() * h,
      0.07 + (heavy ? 0.3 : 0.14) * rand() ** 3,
      0,
      2 * pi
    );
    x.fill();
  }
  scuffs.set(key, c);
  return c;
}
/** Rubbed ink along the folds of a printed carton. Heavy wear bends corners. */
function cardWear(x, w, h, k, heavy) {
  const rand = random(Math.round(w * h)),
    deep = heavy ? 3.2 : 1.7;
  for (let side = 0; side < 4; side++) {
    x.save();
    x.translate(side === 1 || side === 2 ? w : 0, side >= 2 ? h : 0);
    x.rotate((side * pi) / 2);
    const len = side % 2 ? h : w;
    for (let n = 0; n < (len / k) * 0.9 * deep; n++) {
      const u = rand() * len,
        corner = Math.min(u, len - u) < (heavy ? 9 : 4) * k;
      x.fillStyle = `rgba(233,226,210,${0.06 + rand() * (heavy ? 0.5 : 0.38)})`;
      x.fillRect(
        u,
        rand() * 0.15 * k,
        rand() * 1.4 * k,
        (0.05 + rand() * (corner ? 0.5 : 0.16) * deep) * k
      );
    }
    x.restore();
  }
  if (!heavy || Math.min(w, h) < 50 * k) return;
  // A crease is a bright ridge beside a dark fold.
  const creases = [
    [w, 0, 15],
    [0, h, 10],
    [w, h, 7],
  ];
  for (const [cx, cy, size] of creases) {
    const dx = cx ? -1 : 1,
      dy = cy ? -1 : 1,
      far = size * k;
    for (const [shift, color, width] of [
      [0, "rgba(244,238,224,.5)", 0.34],
      [0.4, "rgba(0,0,0,.32)", 0.42],
    ]) {
      x.strokeStyle = color;
      x.lineWidth = width * k;
      x.beginPath();
      x.moveTo(cx + dx * (far + shift * k), cy);
      x.quadraticCurveTo(
        cx + dx * far * 0.46,
        cy + dy * far * 0.5,
        cx,
        cy + dy * (far * 0.8 + shift * k)
      );
      x.stroke();
    }
  }
}
/** Hairline arcs, the way a disc gets scratched in a tray. */
function discWear(x, size, heavy) {
  const rand = random(977);
  x.save();
  x.translate(size / 2, size / 2);
  for (let i = 0; i < (heavy ? 60 : 16); i++) {
    const from = rand() * 2 * pi,
      radius = size * (0.16 + rand() * 0.32);
    x.strokeStyle = `rgba(255,255,255,${0.1 + rand() * (heavy ? 0.35 : 0.16)})`;
    x.lineWidth = size * (0.0006 + rand() * 0.0016);
    x.beginPath();
    x.arc(rand() * 9, rand() * 9, radius, from, from + 0.15 + rand() * 0.8);
    x.stroke();
  }
  x.restore();
}
/** A video shop's sticker, at the bottom right of the front. */
function rentalSticker(x, w, h, k) {
  x.save();
  x.translate(w - 25 * k, h - 19 * k);
  x.rotate(-0.07);
  x.shadowColor = "rgba(0,0,0,.45)";
  x.shadowBlur = 0.9 * k;
  x.shadowOffsetY = 0.35 * k;
  x.fillStyle = "#f2ecd8";
  x.beginPath();
  x.roundRect(-18 * k, -7.5 * k, 36 * k, 15 * k, 1.2 * k);
  x.fill();
  x.shadowColor = "transparent";
  x.fillStyle = "#b3261e";
  x.fillRect(-18 * k, -5.4 * k, 36 * k, 6.6 * k);
  x.textAlign = "center";
  x.textBaseline = "middle";
  x.fillStyle = "#fff8e8";
  x.font = `800 ${5.2 * k}px "Noto Sans", sans-serif`;
  x.fillText("RENTAL", 0, -1.9 * k);
  x.fillStyle = "#2a2722";
  x.font = `700 ${3.1 * k}px "Noto Sans", sans-serif`;
  x.fillText("3 NIGHTS", 0, 4.3 * k);
  // Rubbed by years of thumbs.
  const rand = random(51);
  for (let i = 0; i < 26; i++) {
    x.fillStyle = `rgba(242,236,216,${0.15 + rand() * 0.5})`;
    x.fillRect(
      (-18 + rand() * 34) * k,
      (-5.4 + rand() * 6.4) * k,
      (0.4 + rand() * 2) * k,
      (0.1 + rand() * 0.3) * k
    );
  }
  x.restore();
}

/**
 * Paints one slot. Returns a canvas sized for its real size × detail.
 * wear: 0 mint, 1 played, 2 well loved.
 */
export function paint(
  { slot, finish, cover, mm: [w, h] },
  source,
  region,
  detail,
  under,
  wear = 0
) {
  const small = Math.max(w, h) < 70,
    k = Math.min(detail * (small ? 2 : 1), 2048 / Math.max(w, h)),
    c = surface(w * k, h * k),
    x = pen(c);
  x.imageSmoothingQuality = "high";
  if (under) {
    x.fillStyle = under;
    x.fillRect(0, 0, c.width, c.height);
  }
  const [sx, sy, sw, sh] = region || [0, 0, source.width, source.height];
  // Halve large scans first; one big step down shimmers.
  let pic = source,
    cut = [sx, sy, sw, sh];
  while (cut[2] > c.width * 2.2 && cut[3] > c.height * 2.2) {
    const half = surface(cut[2] / 2, cut[3] / 2),
      y = pen(half);
    y.imageSmoothingQuality = "high";
    y.drawImage(pic, ...cut, 0, 0, half.width, half.height);
    pic = half;
    cut = [0, 0, half.width, half.height];
  }
  x.drawImage(pic, ...cut, 0, 0, c.width, c.height);
  const heavy = wear > 1,
    film = (strength) => {
      x.globalAlpha = strength;
      x.drawImage(filmWear(w, h, heavy), 0, 0, c.width, c.height);
      x.globalAlpha = 1;
    };
  if (heavy && (cover || ["film", "card", "label"].includes(finish))) {
    // Years of light take the blue out of the ink first.
    x.globalCompositeOperation = "multiply";
    x.fillStyle = "rgb(250,240,216)";
    x.fillRect(0, 0, c.width, c.height);
    x.globalCompositeOperation = "source-over";
  }
  // Even a new sleeve has a few hairlines.
  if (finish === "film" || (cover && wear)) film(wear ? 1 : 0.2);
  if (finish === "card" && wear) cardWear(x, c.width, c.height, k, heavy);
  if (slot === "label" && wear) film(heavy ? 0.9 : 0.6);
  if (slot === "disc" && wear) discWear(x, c.width, heavy);
  if (heavy && slot === "front") rentalSticker(x, c.width, c.height, k);
  return c;
}
