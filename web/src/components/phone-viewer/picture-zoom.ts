export interface Point {
  x: number;
  y: number;
}

const MAX_SCALE = 5;
const DOUBLE_TAP_SCALE = 2.5;
const ZOOMED_SCALE = 1.01;
const GLIDE =
  "translate 200ms cubic-bezier(0.22, 1, 0.36, 1), scale 200ms cubic-bezier(0.22, 1, 0.36, 1)";

const clamp = (value: number, limit: number) =>
  Math.min(limit, Math.max(-limit, value));

export class PictureZoom {
  private readonly surface: HTMLElement;
  private readonly getAspect: () => number;
  private readonly onScale: (scale: number) => void;
  private picture: HTMLElement | null = null;
  private scale = 1;
  private offset: Point = { x: 0, y: 0 };

  constructor(
    surface: HTMLElement,
    getAspect: () => number,
    onScale: (scale: number) => void
  ) {
    this.surface = surface;
    this.getAspect = getAspect;
    this.onScale = onScale;
  }

  get isZoomed() {
    return this.scale > ZOOMED_SCALE;
  }

  start() {
    const media = this.surface.querySelector<HTMLElement>(
      "[data-active] .phone-viewer__media"
    );
    const isPicture =
      media?.querySelector("img") != null &&
      !media.querySelector(".screenshot-stage__spoiler");
    this.picture = isPicture ? media : null;
    return isPicture;
  }

  move(from: Point, to: Point, ratio: number) {
    const scale = Math.min(MAX_SCALE, Math.max(1, this.scale * ratio));
    const applied = scale / this.scale;
    const { width, height } = this.surface.getBoundingClientRect();
    const place = (axis: keyof Point, center: number) =>
      to[axis] - center - (from[axis] - center - this.offset[axis]) * applied;
    this.apply(
      scale,
      { x: place("x", width / 2), y: place("y", height / 2) },
      false
    );
  }

  toggle(at: Point, isAnimated: boolean) {
    if (this.isZoomed) {
      this.reset(isAnimated);
      return;
    }
    const { width, height } = this.surface.getBoundingClientRect();
    this.apply(
      DOUBLE_TAP_SCALE,
      {
        x: (width / 2 - at.x) * (DOUBLE_TAP_SCALE - 1),
        y: (height / 2 - at.y) * (DOUBLE_TAP_SCALE - 1),
      },
      isAnimated
    );
  }

  finish() {
    if (!this.isZoomed) this.reset(false);
  }

  reset(isAnimated: boolean) {
    if (this.scale === 1) return;
    this.apply(1, { x: 0, y: 0 }, isAnimated);
  }

  private apply(scale: number, offset: Point, isAnimated: boolean) {
    if (!this.picture) return;
    const { width, height } = this.surface.getBoundingClientRect();
    const aspect = this.getAspect();
    const pictureWidth = Math.min(width, height * aspect);
    const pictureHeight = Math.min(height, width / aspect);
    this.scale = scale;
    this.offset = {
      x: clamp(offset.x, Math.max(0, (pictureWidth * scale - width) / 2)),
      y: clamp(offset.y, Math.max(0, (pictureHeight * scale - height) / 2)),
    };
    const { style } = this.picture;
    style.transition = isAnimated ? GLIDE : "";
    style.scale = scale === 1 ? "" : String(scale);
    style.translate =
      scale === 1 ? "" : `${this.offset.x}px ${this.offset.y}px`;
    this.onScale(scale);
  }
}
