import {
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
} from "react";
import "./marquee-text.scss";

const PIXELS_PER_SECOND = 32;
const GAP = 40;
const CLIP_TOLERANCE_PX = 1;
/** The share of each pass that holds still, as in the keyframes. */
const HOLD = 0.2;

interface MarqueeTextProps {
  children: ReactNode;
  isRunning: boolean;
}

/**
 * Scrolls its text while running, if the parent clips it. The parent must be a
 * one-line box with hidden overflow, and shows its own ellipsis at rest.
 */
export function MarqueeText({
  children,
  isRunning,
}: Readonly<MarqueeTextProps>) {
  const textRef = useRef<HTMLSpanElement>(null);
  const [width, setWidth] = useState(0);

  useLayoutEffect(() => {
    const text = textRef.current;
    const box = text?.closest(".marquee-text")?.parentElement;
    if (!text || !box || !isRunning) {
      setWidth(0);
      return undefined;
    }
    const motion = window.matchMedia("(prefers-reduced-motion: reduce)");
    const measure = () => {
      const full = text.getBoundingClientRect().width;
      const isClipped = full > box.clientWidth + CLIP_TOLERANCE_PX;
      setWidth(isClipped && !motion.matches ? full : 0);
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(box);
    motion.addEventListener("change", measure);
    return () => {
      observer.disconnect();
      motion.removeEventListener("change", measure);
    };
  }, [children, isRunning]);

  const distance = width + GAP;
  const style = {
    "--marquee-gap": `${GAP}px`,
    "--marquee-distance": `${-distance}px`,
    "--marquee-duration": `${distance / PIXELS_PER_SECOND / (1 - HOLD)}s`,
  } as CSSProperties;

  return (
    <span
      className={width ? "marquee-text marquee-text--on" : "marquee-text"}
      style={width ? style : undefined}
    >
      <span ref={textRef}>{children}</span>
      {width > 0 && <span aria-hidden>{children}</span>}
    </span>
  );
}
