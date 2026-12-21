// Plays many cases with one renderer: each view is a plain 2D canvas, and only
// the views that move are drawn again.
import { CaseStage } from "./stage.js";

const FULL = 2 * Math.PI;
/** The angles a player can choose for a case at rest. */
export const ANGLES = {
  front: { yaw: 0, pitch: 0.07 },
  quarter: { yaw: 0.5, pitch: 0.13 },
  spine: { yaw: 1.24, pitch: 0.1 },
  back: { yaw: Math.PI - 0.42, pitch: 0.1 },
};
const OPEN = { yaw: 0.14, pitch: 0.16 };
const TURN = 14000; // ms for one turn of the turntable
const INTENT = 110; // ms the pointer must rest before a case opens
const WHIRL = 13; // radians a second, the top speed while a case is swapped
const PULL = 9.5; // the spring that takes a case to its angle
const GIVE = 0.72; // under 1, so it swings past a little
const calmly = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
const near = (from, to) => to + Math.round((from - to) / FULL) * FULL;

export class CasePlayer {
  constructor({ stock, ratio = 2 } = {}) {
    Object.assign(this, { stock, ratio, views: new Map(), running: false });
    this.watch = new IntersectionObserver((list) => {
      for (const e of list)
        for (const v of this.views.values())
          if (v.el === e.target) {
            v.seen = e.isIntersecting;
            if (v.seen) this.wake();
          }
    });
  }

  get stage() {
    if (!this._stage) {
      this._stage = new CaseStage({ stock: this.stock });
      this._stage.fit = "turn";
    }
    return this._stage;
  }

  /**
   * Adds a view or changes one.
   * width, height   CSS pixels
   * rest            { yaw, pitch }, see ANGLES
   * turntable       turns slowly on its own
   * drag            the pointer can turn it
   * hover           opens while the pointer rests on it
   * onPaint()       after the first picture of each game or size
   * onSwap()        when another game's case takes the place of the old one
   * onZoom(scale)   after a resize, the old size of the case over the new one,
   *                 so the page can ease between them
   */
  view(id, options) {
    const v = this.views.get(id) || {
      id,
      rest: ANGLES.quarter,
      open: 0,
      speed: 0,
      turnBy: 0,
      tipBy: 0,
      hold: 0,
      seen: true,
      drag: true,
      hover: false,
      turntable: false,
    };
    const { width, height, turntable } = v;
    this.views.set(id, Object.assign(v, options));
    if (v.el && (width !== v.width || height !== v.height)) {
      // Resizing a canvas clears it, so that waits for the next drawing.
      v.resized = true;
      v.fresh = true;
      v.was = v.scale;
    }
    // Switched on by hand: a flick that settles into the slow turn.
    if (v.at && v.turntable && !turntable) v.speed = 7;
    this.kick(v);
    return v;
  }

  attach(id, el) {
    const v = this.views.get(id);
    if (!v || v.el === el) return;
    if (v.el) this.watch.unobserve(v.el);
    v.el = el;
    if (!el) return;
    this.#size(v);
    v.fresh = true;
    this.watch.observe(el);
    this.kick(v);
  }

  #size(v) {
    v.el.width = v.width * this.ratio;
    v.el.height = v.height * this.ratio;
  }

  remove(id) {
    const v = this.views.get(id);
    if (!v) return;
    clearTimeout(v.intent);
    v.ticket = null;
    this.attach(id, null);
    this.views.delete(id);
  }

  /** Frees the renderer once nothing is on the page. The next view makes a new one. */
  rest() {
    if (this.views.size || !this._stage) return;
    this._stage.dispose();
    this._stage = null;
  }

  /**
   * game: see CaseStage. The old picture stays until the new one is ready.
   * whirl: spin the case around and swap it while only its edge shows.
   */
  async show(id, game, { whirl = false } = {}) {
    const v = this.views.get(id),
      mine = (v.ticket = {});
    // Print only as fine as this view can show.
    const detail = Math.min(7, Math.max(2.2, (v.height * this.ratio) / 165)),
      ready = { detail, ...game };
    await this.stage.prepare(ready);
    if (v.ticket !== mine) return;
    if (!game.art.media) v.open = 0;
    if (
      whirl &&
      v.game &&
      v.el &&
      v.seen &&
      !v.open &&
      !v.at.open &&
      !calmly()
    ) {
      const { yaw } = v.at,
        half = Math.PI / 2,
        edge = half + Math.ceil((yaw + 0.35 - half) / Math.PI) * Math.PI,
        speed = v.whirl?.speed || Math.abs(v.turnBy);
      v.turned = null;
      v.whirl = {
        next: ready,
        edge,
        speed,
        gain: WHIRL ** 2 / (2 * (edge - yaw)),
      };
    } else {
      const swapped = Boolean(v.game);
      v.whirl = null;
      v.game = ready;
      v.fresh = true;
      v.at ||= { ...v.rest, open: v.open };
      if (swapped) v.onSwap?.();
    }
    this.kick(v);
  }

  /** Holds a turntable at its resting angle for a moment. */
  present(id) {
    const v = this.views.get(id);
    v.hold = 1300;
    this.kick(v);
  }

  /** Opens the case for a moment. */
  peek(id) {
    const v = this.views.get(id);
    if (!v.game?.art.media) return;
    v.open = 1;
    clearTimeout(v.intent);
    v.intent = setTimeout(() => {
      if (!v.inside) v.open = 0;
      this.kick(v);
    }, 1500);
    this.kick(v);
  }

  /** A small push, as if a finger touched it. */
  nudge(id) {
    const v = this.views.get(id);
    if (v.turntable) v.speed = -6;
    else v.turnBy += 5;
    this.kick(v);
  }

  toggle(id) {
    const v = this.views.get(id);
    v.open = v.open ? 0 : 1;
    v.turned = null;
    this.kick(v);
  }

  kick(v) {
    v.dirty = true;
    this.wake();
  }

  wake() {
    if (this.running) return;
    this.running = true;
    let last = performance.now();
    const step = (now) => {
      const dt = Math.min(50, Math.max(1, now - last));
      last = now;
      let busy = false;
      for (const v of this.views.values()) if (this.#step(v, dt)) busy = true;
      if (busy) requestAnimationFrame(step);
      else this.running = false;
    };
    requestAnimationFrame(step);
  }

  #step(v, dt) {
    if (!v.game || !v.el || !v.seen) return false;
    const a = v.at,
      calm = calmly(),
      spins =
        v.turntable && !calm && !v.turned && !v.open && !v.inside && !v.hold;
    v.hold = Math.max(0, v.hold - dt);
    if (!v.dirty && !spins && !v.hold) return false;

    const ease = (ms) => (calm ? 1 : 1 - Math.exp(-dt / ms)),
      t = dt / 1000;
    if (calm) a.open = v.open;
    else if (!v.whirl)
      a.open = v.open
        ? Math.min(1, a.open + dt / 850)
        : Math.max(0, a.open - dt / 700);
    v.speed += ((spins && a.open === 0 ? 1 : 0) - v.speed) * ease(420);
    let done = a.open === v.open && !v.hold;
    if (v.whirl) {
      this.#whirl(v, t);
      a.pitch += (v.rest.pitch - a.pitch) * ease(200);
      done = false;
    } else if (spins) {
      a.yaw += ((FULL * dt) / TURN) * v.speed;
      a.pitch += (v.rest.pitch - a.pitch) * ease(200);
      v.turnBy = v.tipBy = 0;
    } else {
      const goal = v.turned || (v.open ? OPEN : v.rest),
        lean = (!v.turned && v.lean) || { yaw: 0, pitch: 0 },
        yaw = (v.turned ? goal.yaw : near(a.yaw, goal.yaw)) + lean.yaw,
        pitch = goal.pitch + lean.pitch;
      // A turntable stopped by the pointer holds still instead of going home.
      const holds = v.turntable && !calm && v.inside && !v.open && !v.turned;
      if (holds) v.turnBy = v.tipBy = 0;
      else if (calm || v.dragging) {
        const by = [(yaw - a.yaw) * ease(30), (pitch - a.pitch) * ease(30)];
        a.yaw += by[0];
        a.pitch += by[1];
        // Kept, so the case swings on when it is let go.
        [v.turnBy, v.tipBy] = calm
          ? [0, 0]
          : by.map((d) => Math.max(-8, Math.min(8, d / t)));
        done &&= Math.abs(yaw - a.yaw) + Math.abs(pitch - a.pitch) < 0.004;
      } else {
        v.turnBy +=
          ((yaw - a.yaw) * PULL * PULL - v.turnBy * 2 * GIVE * PULL) * t;
        v.tipBy +=
          ((pitch - a.pitch) * PULL * PULL - v.tipBy * 2 * GIVE * PULL) * t;
        a.yaw += v.turnBy * t;
        a.pitch += v.tipBy * t;
        done &&=
          Math.abs(yaw - a.yaw) + Math.abs(pitch - a.pitch) < 0.004 &&
          Math.abs(v.turnBy) + Math.abs(v.tipBy) < 0.02;
      }
    }
    if (!this.stage.use(v.game)) {
      // Dropped from the cache while it was off screen.
      this.stage.prepare(v.game).then(() => this.kick(v));
      return false;
    }
    this.stage.pose = { ...a };
    const s = this.stage.render(v.width, v.height, this.ratio),
      x = v.el.getContext("2d");
    if (v.resized) {
      v.resized = false;
      this.#size(v);
    }
    x.clearRect(0, 0, v.el.width, v.el.height);
    x.drawImage(
      s.canvas,
      s.x,
      s.y,
      s.width,
      s.height,
      0,
      0,
      v.el.width,
      v.el.height
    );
    v.scale = v.height / this.stage.set.frame.dist;
    if (v.fresh) {
      v.fresh = false;
      if (v.was) v.onZoom?.(v.was / v.scale);
      v.was = 0;
      v.onPaint?.();
    }
    v.dirty = !done;
    return v.dirty || spins;
  }

  /** Speeds up to the edge, swaps there, then slows down to the new angle. */
  #whirl(v, t) {
    const w = v.whirl,
      a = v.at;
    if (!w.end) {
      w.speed = Math.min(WHIRL, w.speed + w.gain * t);
      a.yaw += w.speed * t;
      if (a.yaw < w.edge) return;
      v.game = w.next;
      v.fresh = true;
      const turns = Math.ceil((w.edge + 2.2 - v.rest.yaw) / FULL);
      w.end = v.turntable ? w.edge + 4 : v.rest.yaw + turns * FULL;
      w.slow = w.speed ** 2 / (2 * (w.end - w.edge));
      v.onSwap?.();
      return;
    }
    const left = w.end - a.yaw,
      slowest = (FULL * 1000) / TURN;
    w.speed = Math.sqrt(Math.max(0, 2 * w.slow * left));
    a.yaw += w.speed * t;
    if (v.turntable ? w.speed > slowest * 1.1 : left > 0.5) return;
    // The spring or the turntable takes over at the speed it has now.
    v.whirl = null;
    v.turnBy = w.speed;
    v.speed = 1;
  }

  /** Event handlers for the element over a view. tap() runs on a real click. */
  handlers(id, tap) {
    const get = () => this.views.get(id);
    const leave = () => {
      const v = get();
      if (!v) return;
      clearTimeout(v.intent);
      if (v.dragging) return;
      Object.assign(v, { inside: false, lean: null, turned: null });
      if (v.hover) v.open = 0;
      this.kick(v);
    };
    const enter = () => {
      const v = get();
      if (!v || v.inside) return;
      v.inside = true;
      clearTimeout(v.intent);
      v.intent = setTimeout(() => {
        if (
          !v.inside ||
          v.dragging ||
          v.turned ||
          !v.hover ||
          !v.game?.art.media
        )
          return;
        v.open = 1;
        this.kick(v);
      }, INTENT);
      this.kick(v);
    };
    return {
      enter: (e) => {
        if (e.pointerType === "mouse") enter();
      },
      leave,
      focus: (e) => {
        if (e.currentTarget.matches(":focus-visible")) enter();
      },
      blur: leave,
      down: (e) => {
        const v = get();
        v.moved = false;
        if (!v.drag || !v.at) return;
        v.from = {
          x: e.clientX,
          y: e.clientY,
          scale: v.width / e.currentTarget.getBoundingClientRect().width,
        };
        e.currentTarget.setPointerCapture?.(e.pointerId);
      },
      move: (e) => {
        const v = get();
        if (!v.at) return;
        if (v.from) {
          const dx = (e.clientX - v.from.x) * v.from.scale,
            dy = (e.clientY - v.from.y) * v.from.scale;
          if (!v.moved && Math.hypot(dx, dy) > 4) {
            // Turning a case shuts it, so its back and spine can be seen.
            v.moved = v.dragging = true;
            clearTimeout(v.intent);
            if (v.hover) v.open = 0;
            Object.assign(v.from, { yaw: v.at.yaw, pitch: v.at.pitch });
          }
          if (v.moved) {
            v.turned = {
              yaw: v.from.yaw + dx * 0.012,
              pitch: Math.max(-0.6, Math.min(0.75, v.from.pitch + dy * 0.006)),
            };
            this.kick(v);
          }
        } else if (
          e.pointerType === "mouse" &&
          v.drag &&
          !v.turned &&
          !calmly()
        ) {
          const r = e.currentTarget.getBoundingClientRect();
          v.lean = {
            yaw: ((e.clientX - r.left) / r.width - 0.5) * 0.4,
            pitch: ((e.clientY - r.top) / r.height - 0.5) * 0.2,
          };
          this.kick(v);
        }
      },
      up: (e) => {
        const v = get();
        v.from = null;
        if (!v.dragging) return;
        v.dragging = false;
        if (e.pointerType !== "mouse") leave();
      },
      click: (e) => {
        const v = get();
        if (v.moved) v.moved = false;
        else tap?.(e);
      },
      key: (e) => {
        const v = get(),
          by = { ArrowLeft: -0.4, ArrowRight: 0.4 }[e.key];
        if (!by || !v.at || !v.drag) return;
        e.preventDefault();
        if (v.hover) v.open = 0;
        const { yaw, pitch } = v.turned || v.at;
        v.turned = { yaw: yaw + by, pitch };
        this.kick(v);
      },
    };
  }
}
