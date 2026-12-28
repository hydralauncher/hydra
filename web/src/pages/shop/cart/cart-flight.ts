import type { ShopItem } from "../catalogue/shop-model";
import "./cart-flight.scss";

const STEPS = 16;
const FADE_START = 0.85;
const POINTER_OFFSET = { x: 40, y: 36 };
const REDUCED_MS = 150;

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
  const lift = Math.min(120, 60 + Math.abs(dx) * 0.08);
  return Array.from({ length: STEPS + 1 }, (_, step) => {
    const t = step / STEPS;
    const bend = 2 * (1 - t) * t;
    const x = bend * dx * 0.35 + t * t * dx;
    const y = bend * (dy * 0.35 - lift) + t * t * dy;
    const scale = 1 - 0.78 * t * t;
    const turn = -7 * Math.sin(Math.PI * t);
    return {
      transform: `translate(${x}px, ${y}px) scale(${scale}) rotate(${turn}deg)`,
      opacity:
        t < FADE_START ? 1 : 1 - ((t - FADE_START) / (1 - FADE_START)) * 0.7,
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
        duration: Math.max(560, Math.min(700, 520 + Math.hypot(dx, dy) * 0.12)),
        easing: "cubic-bezier(0.45, 0.05, 0.35, 1)",
      });

  const land = () => {
    thumb.remove();
    onLanded();
  };
  flight.addEventListener("finish", land, { once: true });
  flight.addEventListener("cancel", land, { once: true });
}
