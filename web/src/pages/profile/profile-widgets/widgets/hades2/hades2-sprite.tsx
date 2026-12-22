import { useEffect, useRef, type CSSProperties } from "react";
import cn from "classnames";

const MS_PER_SECOND = 1000;

interface Hx2SpriteProps {
  src?: string;
  frames: number;
  cols: number;
  width: number;
  height: number;
  fps: number;
  once?: boolean;
  reduced: boolean;
  className?: string;
}

export function Hx2Sprite({
  src,
  frames,
  cols,
  width,
  height,
  fps,
  once = false,
  reduced,
  className,
}: Readonly<Hx2SpriteProps>) {
  const ref = useRef<HTMLSpanElement>(null);

  useEffect(() => {
    const element = ref.current;
    if (!element || !src) return;
    const show = (index: number) => {
      element.style.backgroundPosition = `${-(index % cols) * width}px ${-Math.floor(index / cols) * height}px`;
    };
    if (reduced) {
      show(once ? frames - 1 : 0);
      return;
    }
    const start = performance.now();
    let last = -1;
    let raf = 0;
    const tick = (now: number) => {
      const raw = Math.floor(((now - start) / MS_PER_SECOND) * fps);
      const index = once ? Math.min(raw, frames - 1) : raw % frames;
      if (index !== last) {
        last = index;
        show(index);
      }
      if (!once || index < frames - 1) raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [src, frames, cols, width, height, fps, once, reduced]);

  if (!src) return null;
  const rows = Math.ceil(frames / cols);
  const style: CSSProperties = {
    width,
    height,
    backgroundImage: `url(${JSON.stringify(src)})`,
    backgroundSize: `${cols * width}px ${rows * height}px`,
  };
  return <span ref={ref} className={cn("spr", className)} style={style} />;
}
