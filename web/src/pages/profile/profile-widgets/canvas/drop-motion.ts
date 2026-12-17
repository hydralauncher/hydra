export interface PendingFlip {
  id: string;
  from: DOMRect | null;
}

const THUD_RADIUS = 1400;
const THUD_DURATION = 340;
const THUD_DELAY_DIVISOR = 4.5;
const SLAM_DURATION = 130;
const GLIDE_THUD_DELAY = 195;
const SLAM_THUD_DELAY = 130;
const GLIDE_CLEANUP_MS = 320;
const DUST_MAX = 26;
const DUST_LIFETIME_MS = 1200;
const LOCK_EASE = "cubic-bezier(.55,0,.85,.45)";
const SETTLE =
  "translate .3s cubic-bezier(.22,1,.36,1), box-shadow .3s cubic-bezier(.22,1,.36,1), border-color .15s ease";

export const prefersReducedMotion = () =>
  typeof window.matchMedia === "function" &&
  window.matchMedia("(prefers-reduced-motion: reduce)").matches;

const widgetEl = (grid: HTMLElement, id: string) =>
  grid.querySelector<HTMLElement>(`[data-wid="${CSS.escape(id)}"]`);

export function slam(el: HTMLElement) {
  if (prefersReducedMotion() || !el.animate) return;
  el.animate([{ transform: "scale(1.03)" }, { transform: "none" }], {
    duration: SLAM_DURATION,
    easing: LOCK_EASE,
  });
}

export function dust(grid: HTMLElement, el: HTMLElement) {
  const x0 = el.offsetLeft;
  const y0 = el.offsetTop;
  const w = el.offsetWidth;
  const h = el.offsetHeight;
  const n = Math.min(DUST_MAX, 10 + Math.round(w / 40));
  for (let i = 0; i < n; i++) {
    const p = document.createElement("i");
    p.className = "widget-canvas__dust";
    const side = i < n - 6 ? "b" : i % 2 ? "l" : "r";
    const s = 10 + Math.random() * 14;
    let x: number;
    let y: number;
    let dx: number;
    let dy: number;
    if (side === "b") {
      x = x0 + Math.random() * w;
      y = y0 + h + 1 + Math.random() * 3;
      dx = ((x - (x0 + w / 2)) / (w / 2)) * (14 + Math.random() * 26);
      dy = Math.random() * 8 - 3;
    } else {
      x = side === "l" ? x0 - 2 : x0 + w + 2;
      y = y0 + h - Math.random() * Math.min(48, h * 0.35);
      dx = (side === "l" ? -1 : 1) * (12 + Math.random() * 22);
      dy = -(Math.random() * 10);
    }
    p.style.cssText = `left: ${x - s / 2}px; top: ${y - s / 2}px; width: ${s}px; height: ${s}px`;
    grid.appendChild(p);
    const animation = p.animate(
      [
        { transform: "translate(0, 0) scale(.5)", opacity: 0.9 },
        {
          transform: `translate(${dx}px, ${dy}px) scale(${1.4 + Math.random()})`,
          opacity: 0,
        },
      ],
      {
        duration: 480 + Math.random() * 360,
        easing: "cubic-bezier(.15,.7,.3,1)",
      }
    );
    animation.onfinish = () => p.remove();
    window.setTimeout(() => p.remove(), DUST_LIFETIME_MS);
  }
}

export function thud(grid: HTMLElement, id: string, delay: number) {
  if (prefersReducedMotion() || !grid.animate) return;
  window.setTimeout(() => {
    const me = widgetEl(grid, id);
    if (!me?.animate) return;
    const r = me.getBoundingClientRect();
    const cx = r.left + r.width / 2;
    const cy = r.top + r.height / 2;
    dust(grid, me);
    grid.querySelectorAll<HTMLElement>("article[data-wid]").forEach((el) => {
      if (el === me || !el.animate) return;
      const b = el.getBoundingClientRect();
      const bx = b.left + b.width / 2;
      const d = Math.hypot(bx - cx, b.top + b.height / 2 - cy);
      if (d > THUD_RADIUS) return;
      const k = Math.max(0.25, 1 - d / THUD_RADIUS);
      const y = 3.2 * k;
      const x = (bx < cx ? -1 : 1) * 0.9 * k;
      el.animate(
        [
          { transform: "none" },
          { transform: `translate(${x}px, ${-y}px)`, offset: 0.3 },
          {
            transform: `translate(${-x * 0.5}px, ${y * 0.45}px)`,
            offset: 0.6,
          },
          {
            transform: `translate(${x * 0.2}px, ${-y * 0.15}px)`,
            offset: 0.82,
          },
          { transform: "none" },
        ],
        {
          duration: THUD_DURATION,
          delay: Math.round(d / THUD_DELAY_DIVISOR),
          easing: "ease-out",
        }
      );
    });
  }, delay);
}

export function playDrop(grid: HTMLElement, flip: PendingFlip) {
  const el = widgetEl(grid, flip.id);
  if (!el) return;
  if (flip.from && !prefersReducedMotion()) {
    const to = el.getBoundingClientRect();
    const fx = flip.from.left - to.left;
    const fy = flip.from.top - to.top;
    if (Math.abs(fx) + Math.abs(fy) > 1) {
      el.style.transition = SETTLE;
      el.style.transform = `translate(${fx}px, ${fy}px) scale(1.03)`;
      void el.offsetWidth;
      el.style.transition = `transform .2s ${LOCK_EASE}, ${SETTLE}`;
      el.style.transform = "";
      window.setTimeout(() => {
        el.style.transition = "";
      }, GLIDE_CLEANUP_MS);
      thud(grid, flip.id, GLIDE_THUD_DELAY);
      return;
    }
  }
  slam(el);
  thud(grid, flip.id, SLAM_THUD_DELAY);
}
