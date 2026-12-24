import {
  createContext,
  useContext,
  useEffect,
  useRef,
  type CSSProperties,
} from "react";
import cn from "classnames";

const MS_PER_SECOND = 1000;

export const Hx2VisibleContext = createContext(false);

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
  const elapsed = useRef(0);
  const visible = useContext(Hx2VisibleContext);

  useEffect(() => {
    elapsed.current = 0;
  }, [src, frames, fps, once]);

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
    const frameAt = (time: number) => {
      const raw = Math.floor((time / MS_PER_SECOND) * fps);
      return once ? Math.min(raw, frames - 1) : raw % frames;
    };
    let last = frameAt(elapsed.current);
    show(last);
    if (!visible) return;
    const start = performance.now() - elapsed.current;
    let raf = 0;
    const tick = (now: number) => {
      elapsed.current = Math.max(0, now - start);
      const index = frameAt(elapsed.current);
      if (index !== last) {
        last = index;
        show(index);
      }
      if (!once || index < frames - 1) raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [src, frames, cols, width, height, fps, once, reduced, visible]);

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
