import { useRef, type RefObject } from "react";
import { CoinIcon } from "@renderer/components/gamification";
import "./spinning-coin.scss";

const FACE_PX = 32;
const EDGE_LAYERS = 11;
const EDGE_DEPTH_PX = 4.4;
const EASING = "cubic-bezier(0.5, 0, 0.15, 1)";
const GLINT_EASING = "cubic-bezier(0.4, 0, 0.3, 1)";
const SPIN_MS = 1200;
const GLINTS = {
  back: { delay: 280, duration: 420 },
  front: { delay: 560, duration: 760 },
};

const layerDepth = (index: number) =>
  (index / (EDGE_LAYERS - 1) - 0.5) * EDGE_DEPTH_PX;

export function useCoinSpin() {
  const coinRef = useRef<HTMLSpanElement>(null);

  const spin = () => {
    const coin = coinRef.current;
    if (!coin || coin.getAnimations().length > 0) return;
    coin.animate(
      [
        { transform: "rotateX(8deg) rotateY(-26deg)" },
        { transform: "rotateX(8deg) rotateY(334deg)" },
      ],
      { duration: SPIN_MS, easing: EASING }
    );
    for (const [side, timing] of Object.entries(GLINTS)) {
      coin
        .querySelector(`.shop-coin__face--${side} i`)
        ?.animate(
          [{ backgroundPosition: "130% 0" }, { backgroundPosition: "-30% 0" }],
          { ...timing, easing: GLINT_EASING }
        );
    }
  };

  return { coinRef, spin };
}

export function SpinningCoin({
  coinRef,
}: Readonly<{ coinRef: RefObject<HTMLSpanElement | null> }>) {
  return (
    <span className="shop-coin" aria-hidden="true">
      <span ref={coinRef} className="shop-coin__body">
        {Array.from({ length: EDGE_LAYERS }, (_, index) => (
          <span
            key={index}
            className="shop-coin__edge"
            style={{ transform: `translateZ(${layerDepth(index)}px)` }}
          />
        ))}
        <span className="shop-coin__spine" />
        {(["back", "front"] as const).map((side) => (
          <span
            key={side}
            className={`shop-coin__face shop-coin__face--${side}`}
          >
            <CoinIcon size={FACE_PX} />
            <i />
          </span>
        ))}
      </span>
    </span>
  );
}
