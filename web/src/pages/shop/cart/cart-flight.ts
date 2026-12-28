import type { ShopItem } from "../catalogue/shop-model";
import "./cart-flight.scss";

const STEPS = 16;
const FADE_START = 0.85;
const POINTER_OFFSET = { x: 40, y: 36 };
const REDUCED_MS = 150;
const MIN_FLIGHT_MS = 560;
const MAX_FLIGHT_MS = 700;
const BASE_FLIGHT_MS = 520;
const FLIGHT_MS_PER_PX = 0.12;
const FLIGHT_EASING = "cubic-bezier(0.45, 0.05, 0.35, 1)";
const MIN_LIFT = 60;
const MAX_LIFT = 120;
const LIFT_PER_PX = 0.08;
const BEND = 0.35;
const SHRINK = 0.78;
const TILT_DEG = -7;
const FADE_AMOUNT = 0.7;

export interface Point {
  x: number;
  y: number;
}

const createThumb = (item: ShopItem, previewUrl: string | null) => {
  if (item.kind === "frame" && item.frame.assetType === "VIDEO") {
    const video = document.createElement("video");
    video.src = item.frame.assetUrl;
    video.muted = true;
    video.autoplay = true;
    video.playsInline = true;
    return video;
  }
  const image = document.createElement("img");
  image.alt = "";
  const src = item.kind === "frame" ? item.frame.assetUrl : previewUrl;
  if (src) image.src = src;
  return image;
};

const flightPath = (dx: number, dy: number): Keyframe[] => {
  const lift = Math.min(MAX_LIFT, MIN_LIFT + Math.abs(dx) * LIFT_PER_PX);
  return Array.from({ length: STEPS + 1 }, (_, step) => {
    const t = step / STEPS;
    const bend = 2 * (1 - t) * t;
    const x = bend * dx * BEND + t * t * dx;
    const y = bend * (dy * BEND - lift) + t * t * dy;
    const scale = 1 - SHRINK * t * t;
    const turn = TILT_DEG * Math.sin(Math.PI * t);
    return {
      transform: `translate(${x}px, ${y}px) scale(${scale}) rotate(${turn}deg)`,
      opacity:
        t < FADE_START
          ? 1
          : 1 - ((t - FADE_START) / (1 - FADE_START)) * FADE_AMOUNT,
    };
  });
};

export function flyToCart(
  item: ShopItem,
  previewUrl: string | null,
  from: Point,
  cart: HTMLElement,
  onLanded: () => void
) {
  const thumb = document.createElement("div");
  thumb.className = `shop-flight shop-flight--${item.kind}`;
  thumb.style.left = `${from.x - POINTER_OFFSET.x}px`;
  thumb.style.top = `${from.y - POINTER_OFFSET.y}px`;
  thumb.setAttribute("aria-hidden", "true");
  thumb.append(createThumb(item, previewUrl));
  document.body.append(thumb);

  const target = cart.getBoundingClientRect();
  const dx = target.left + target.width / 2 - from.x;
  const dy = target.top + target.height / 2 - from.y;
  const isReduced = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const flight = isReduced
    ? thumb.animate([{ opacity: 1 }, { opacity: 0 }], REDUCED_MS)
    : thumb.animate(flightPath(dx, dy), {
        duration: Math.max(
          MIN_FLIGHT_MS,
          Math.min(
            MAX_FLIGHT_MS,
            BASE_FLIGHT_MS + Math.hypot(dx, dy) * FLIGHT_MS_PER_PX
          )
        ),
        easing: FLIGHT_EASING,
      });

  const land = () => {
    thumb.remove();
    onLanded();
  };
  flight.addEventListener("finish", land, { once: true });
  flight.addEventListener("cancel", land, { once: true });
}
