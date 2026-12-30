import {
  useLayoutEffect,
  useRef,
  useState,
  type ButtonHTMLAttributes,
  type HTMLAttributes,
  type ReactNode,
} from "react";
import cn from "classnames";
import { useGameTip } from "../slot-game/game-tip-layer";
import { useP3R } from "./p3r-kit";

export interface TileSize {
  w: number;
  h: number;
  variant: boolean;
}

const CELL = 168;
const GAP = 12;
const TIP_CLASSES = {
  host: "p3r-host",
  tip: "p3r-src",
  layer: "p3r p3r-layer",
};

export const tileWidth = (columns: number) => columns * (CELL + GAP) - GAP;

interface TileProps extends HTMLAttributes<HTMLDivElement> {
  size: TileSize;
  name: string;
  summary: string;
  bg?: ReactNode;
  tip?: ReactNode;
  interactive?: boolean;
}

export function Tile({
  size,
  name,
  summary,
  bg,
  tip: hint,
  interactive,
  className,
  children,
  style,
  ...rest
}: Readonly<TileProps>) {
  const { isEditing } = useP3R();
  const fitRef = useRef<HTMLDivElement>(null);
  const [frame, setFrame] = useState<{ w: number; h: number } | null>(null);
  const tip = useGameTip(fitRef, isEditing, TIP_CLASSES);
  const width = tileWidth(size.w);
  const height = tileWidth(size.h);

  useLayoutEffect(() => {
    const element = fitRef.current;
    if (!element) return;
    const measure = () => {
      const { clientWidth: w, clientHeight: h } = element;
      if (w && h) {
        setFrame((current) =>
          current?.w === w && current.h === h ? current : { w, h }
        );
      }
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const scale = frame ? Math.min(frame.w / width, frame.h / height) : 1;
  const full = frame
    ? { w: frame.w / scale, h: frame.h / scale }
    : { w: width, h: height };
  const code = `${size.w}${size.h}`;

  return (
    <div ref={fitRef} className="p3r-fit" {...tip.handlers}>
      <div
        {...rest}
        className={cn(
          "tl",
          Boolean(hint) && "p3r-host",
          `s${code}`,
          size.variant && ["szt", `v${code}`],
          name,
          className
        )}
        role={interactive ? "group" : "img"}
        aria-label={summary}
        inert={isEditing}
        style={{
          ...style,
          position: "absolute",
          width: full.w,
          height: full.h,
          transform: `scale(${scale})`,
          visibility: frame ? undefined : "hidden",
        }}
      >
        {hint}
        {bg}
        <div
          className="p3r-box"
          style={{
            left: (full.w - width) / 2,
            top: (full.h - height) / 2,
            width,
            height,
          }}
        >
          {children}
        </div>
      </div>
      {tip.layer}
    </div>
  );
}

export function Arrow(
  props: Readonly<ButtonHTMLAttributes<HTMLButtonElement>>
) {
  return <button type="button" tabIndex={-1} {...props} />;
}
