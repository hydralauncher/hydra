// A grid of dots behind a case. It ripples: dots grow in behind a ring, the
// pointer pushes them, and a landing case sends a shock through them.
// Plain 2D canvas, so a page full of widgets needs no extra WebGL context.

const FULL = 2 * Math.PI;
const PULL = 225; // spring back to the grid
const DRAG = 9.5; // low enough to swing past once or twice
const LINK = 300; // how much a dot drags its neighbours along
const REACH = 92; // px around the pointer
const LEVELS = 12; // steps of brightness, each one is a single fill
const calmly = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
const smooth = (t) => {
  const x = Math.min(1, Math.max(0, t));
  return x * x * (3 - 2 * x);
};

// One loop for every field on the page. It stops when nothing moves.
const awake = new Set();
let frame = 0,
  last = 0;
function loop(now) {
  const dt = Math.min(0.04, Math.max(0.001, (now - last) / 1000));
  last = now;
  for (const field of awake) if (!field.step(dt)) awake.delete(field);
  frame = awake.size ? requestAnimationFrame(loop) : 0;
}

export class DotField {
  /** A look is { rest: [r, g, b, alpha], lit: [r, g, b, alpha] }. */
  constructor(canvas, { width, height, gap = 16, ratio = 2 }) {
    Object.assign(this, {
      canvas,
      gap,
      ratio,
      looks: [null, null],
      now: 0,
      waves: [],
      glow: 0,
    });
    this.at = { x: 0, y: 0, time: 0, inside: false };
    this.#grid(width, height);
  }

  #grid(width, height) {
    const { gap, ratio, canvas } = this,
      side = Math.floor(width / 2 / gap),
      cols = side * 2 + 1,
      rows = Math.max(1, Math.floor((height - gap / 2) / gap) + 1),
      count = cols * rows;
    Object.assign(this, { width, height, cols, rows, count });
    for (const name of [
      "x",
      "y",
      "ox",
      "oy",
      "vx",
      "vy",
      "size",
      "grow",
      "heat",
    ])
      this[name] = new Float32Array(count);
    this.goal = new Uint8Array(count);
    this.look = new Uint8Array(count);
    for (let i = 0; i < count; i++) {
      this.x[i] = width / 2 + ((i % cols) - side) * gap;
      this.y[i] = gap / 2 + Math.floor(i / cols) * gap;
    }
    canvas.width = width * ratio;
    canvas.height = height * ratio;
  }

  /**
   * Changes the look, or takes the dots away with null. A ring runs out from
   * (x, y); dots change as it passes them.
   */
  set(look, { x = this.width / 2, y = this.height / 2, instant = false } = {}) {
    if (look) {
      // A third look can arrive while two are on screen. Reuse the older slot.
      if (this.looks[this.now]) this.now = 1 - this.now;
      this.looks[this.now] = look;
    }
    if (instant || calmly()) {
      this.waves = [];
      this.goal.fill(look ? 1 : 0);
      this.size.fill(look ? 1 : 0);
      this.grow.fill(0);
      this.look.fill(this.now);
      this.draw();
      return;
    }
    this.#wave({
      x,
      y,
      kind: look ? "show" : "hide",
      look: this.now,
      power: look ? 1 : 0.5,
      far: this.#far(x, y),
    });
  }

  /** A push that runs outward and fades. power 1 is a case landing. */
  shock(x = this.width / 2, y = this.height / 2, power = 1) {
    if (!calmly()) this.#wave({ x, y, kind: "push", power, far: 300 });
  }

  /** Grows or shrinks the grid around its middle. New dots ripple in. */
  resize(width, height) {
    const { width: w, height: h } = this,
      shown = this.goal.some(Boolean);
    this.waves = [];
    this.#grid(width, height);
    this.look.fill(this.now);
    if (!shown) return this.draw();
    const all = calmly();
    for (let i = 0; i < this.count; i++)
      if (all || (Math.abs(this.x[i] - width / 2) <= w / 2 && this.y[i] <= h))
        this.goal[i] = this.size[i] = 1;
    this.draw();
    if (!all)
      this.#wave({
        x: width / 2,
        y: h / 2,
        kind: "show",
        look: this.now,
        power: 0.6,
        far: this.#far(width / 2, h / 2),
      });
  }

  point(x, y) {
    const { at } = this,
      time = performance.now(),
      gone = Math.max(8, time - at.time) / 1000;
    if (at.inside && !calmly()) {
      const px = (x - at.x) / gone,
        py = (y - at.y) / gone,
        fast = Math.hypot(px, py);
      if (fast > 20) {
        const push = 130 * Math.tanh(fast / 700);
        for (let i = 0; i < this.count; i++) {
          const ex = this.x[i] + this.ox[i] - x,
            ey = this.y[i] + this.oy[i] - y,
            d = Math.hypot(ex, ey);
          if (d > REACH) continue;
          const near = smooth(1 - d / REACH) * push * Math.min(1, gone * 60);
          this.vx[i] += near * (px / fast + (0.7 * ex) / (d || 1));
          this.vy[i] += near * (py / fast + (0.7 * ey) / (d || 1));
        }
      }
    }
    Object.assign(at, { x, y, time, inside: true });
    this.#wake();
  }

  leave() {
    this.at.inside = false;
    this.#wake();
  }

  #far(x, y) {
    return Math.hypot(
      Math.max(x, this.width - x),
      Math.max(y, this.height - y)
    );
  }

  #wave(wave) {
    const reach = new Float32Array(this.count);
    for (let i = 0; i < this.count; i++)
      reach[i] = Math.hypot(this.x[i] - wave.x, this.y[i] - wave.y);
    // A look crosses any widget in about the same time. A shock keeps its pace.
    const speed = wave.kind === "push" ? 620 : wave.far / 0.7;
    this.waves.push({ ...wave, reach, front: -1, speed });
    if (this.waves.length > 6) this.waves.shift();
    this.#wake();
  }

  #wake() {
    if (!this.looks[this.now]) return;
    awake.add(this);
    if (frame) return;
    last = performance.now();
    frame = requestAnimationFrame(loop);
  }

  #pass(wave, dt) {
    const from = wave.front,
      to = (wave.front += wave.speed * dt);
    for (let i = 0; i < this.count; i++) {
      const d = wave.reach[i];
      if (d <= from || d > to) continue;
      const left = 1 - d / wave.far,
        force =
          wave.power *
          (wave.kind === "push" ? smooth(left) : 0.45 + 0.55 * left),
        push = 230 * force;
      if (d > 1) {
        this.vx[i] += ((this.x[i] - wave.x) / d) * push;
        this.vy[i] += ((this.y[i] - wave.y) / d) * push;
      }
      this.heat[i] = Math.max(this.heat[i], Math.min(1, force));
      if (wave.kind === "hide") this.goal[i] = 0;
      if (wave.kind !== "show") continue;
      this.goal[i] = 1;
      this.look[i] = wave.look;
    }
  }

  /** Moves everything on by dt seconds. Returns false once it is all still. */
  step(dt) {
    const { cols, rows, count, ox, oy, vx, vy, size, grow, heat, goal, at } =
        this,
      times = Math.ceil(dt * 120),
      t = dt / times;
    for (const wave of this.waves) this.#pass(wave, dt);
    this.waves = this.waves.filter((wave) => wave.front < wave.far + this.gap);
    this.glow += ((at.inside ? 1 : 0) - this.glow) * (1 - Math.exp(-dt / 0.16));

    for (let n = 0; n < times; n++) {
      for (let i = 0; i < count; i++) {
        const col = i % cols,
          l = col ? i - 1 : i,
          r = col < cols - 1 ? i + 1 : i,
          u = i >= cols ? i - cols : i,
          d = i < count - cols ? i + cols : i;
        vx[i] +=
          ((ox[l] + ox[r] + ox[u] + ox[d]) * 0.25 - ox[i]) * LINK * t -
          (ox[i] * PULL + vx[i] * DRAG) * t;
        vy[i] +=
          ((oy[l] + oy[r] + oy[u] + oy[d]) * 0.25 - oy[i]) * LINK * t -
          (oy[i] * PULL + vy[i] * DRAG) * t;
        grow[i] += ((goal[i] - size[i]) * 420 - grow[i] * 21) * t;
      }
      for (let i = 0; i < count; i++) {
        ox[i] += vx[i] * t;
        oy[i] += vy[i] * t;
        size[i] = Math.max(0, size[i] + grow[i] * t);
      }
    }

    const cool = Math.exp(-dt / 0.42);
    let busy =
      this.waves.length > 0 || Math.abs((at.inside ? 1 : 0) - this.glow) > 0.01;
    for (let i = 0; i < count; i++) {
      heat[i] *= cool;
      if (!busy)
        busy =
          heat[i] > 0.02 ||
          Math.abs(ox[i]) + Math.abs(oy[i]) > 0.05 ||
          Math.abs(vx[i]) + Math.abs(vy[i]) > 1 ||
          Math.abs(goal[i] - size[i]) + Math.abs(grow[i]) > 0.02;
    }
    if (!busy) {
      for (const list of [ox, oy, vx, vy, heat, grow]) list.fill(0);
      size.set(goal);
    }
    this.draw();
    return busy;
  }

  draw() {
    const { canvas, ratio, looks, at } = this,
      c = canvas.getContext("2d"),
      paths = new Map();
    c.setTransform(ratio, 0, 0, ratio, 0, 0);
    c.clearRect(0, 0, this.width, this.height);
    for (let i = 0; i < this.count; i++) {
      if (this.size[i] < 0.02) continue;
      const x = this.x[i] + this.ox[i],
        y = this.y[i] + this.oy[i],
        fast = Math.hypot(this.vx[i], this.vy[i]);
      let lit = Math.max(this.heat[i], Math.min(0.8, fast / 260));
      if (this.glow > 0.01) {
        const d = Math.hypot(x - at.x, y - at.y);
        if (d < REACH)
          lit = Math.max(lit, smooth(1 - d / REACH) * 0.5 * this.glow);
      }
      const level = Math.round(lit * (LEVELS - 1)),
        key = this.look[i] * LEVELS + level,
        r = 1.1 * this.size[i] * (1 + 1.5 * lit);
      let path = paths.get(key);
      if (!path) paths.set(key, (path = new Path2D()));
      // Fast dots smear along their path.
      const smear = Math.min(4, Math.max(0, fast - 40) * 0.016),
        turn = smear ? Math.atan2(this.vy[i], this.vx[i]) : 0;
      path.moveTo(
        x + Math.cos(turn) * (r + smear),
        y + Math.sin(turn) * (r + smear)
      );
      path.ellipse(x, y, r + smear, r, turn, 0, FULL);
    }
    for (const [key, path] of paths) {
      const look = looks[Math.floor(key / LEVELS)];
      if (!look) continue;
      const t = (key % LEVELS) / (LEVELS - 1),
        [r, g, b, a] = look.rest.map((v, k) => v + (look.lit[k] - v) * t);
      c.fillStyle = `rgba(${Math.round(r)},${Math.round(g)},${Math.round(b)},${a.toFixed(3)})`;
      c.fill(path);
    }
  }
}
