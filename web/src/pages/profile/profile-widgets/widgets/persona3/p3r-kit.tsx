import {
  createContext,
  useContext,
  useLayoutEffect,
  useRef,
  type CSSProperties,
  type ReactNode,
} from "react";
import cn from "classnames";
import type { TFunction } from "i18next";
import type { GameArt } from "../slot-game/game-art";
import type { P3RText, Pair } from "./p3r-text";

export interface P3RView {
  art: GameArt;
  text: P3RText;
  pt: boolean;
  t: TFunction<"user_profile">;
  locale: string;
  isEditing: boolean;
}

export const P3RContext = createContext<P3RView | null>(null);

export function useP3R() {
  const view = useContext(P3RContext);
  if (!view) throw new Error("Persona 3 Reload view is missing");
  return view;
}

export const pick = (view: P3RView, pair: Pair | undefined) =>
  pair ? pair[view.pt ? 1 : 0] || pair[0] : "";

export const gameName = (view: P3RView, name: string) =>
  (view.pt && view.text.names[name]) || name;

export const formatNumber = (view: P3RView, value: number) =>
  value.toLocaleString(view.locale);

export const playTime = (seconds: number) =>
  `${Math.floor(seconds / 3600)}:${String(
    Math.floor((seconds % 3600) / 60)
  ).padStart(2, "0")}`;

export const spriteOf = (view: P3RView, key: string) =>
  (view.pt ? view.text.spritesPt[key] : undefined) ?? view.text.sprites[key];

interface SpProps {
  id: string;
  h?: number;
  w?: number;
  maxW?: number;
  className?: string;
  style?: CSSProperties;
}

export function Sp({ id, h, w, maxW, className, style }: Readonly<SpProps>) {
  const view = useP3R();
  const rect = spriteOf(view, id);
  if (!rect) return null;
  const [atlas, x, y, width, height] = rect;
  const item = view.art.item(`a${atlas}`);
  if (!item) return null;
  let scale = w === undefined ? (h ?? height) / height : w / width;
  if (maxW !== undefined) scale = Math.min(scale, maxW / width);
  return (
    <i
      className={cn("sp", className)}
      style={{
        width: width * scale,
        height: height * scale,
        backgroundImage: `url(${JSON.stringify(view.art.src(`a${atlas}`))})`,
        backgroundSize: `${item.w * scale}px ${item.h * scale}px`,
        backgroundPosition: `${-x * scale}px ${-y * scale}px`,
        ...style,
      }}
    />
  );
}

export function Dg({
  value,
  set,
  h,
  className,
}: Readonly<{
  value: string | number;
  set: string;
  h: number;
  className?: string;
}>) {
  const view = useP3R();
  return (
    <span className={cn("dg", className)}>
      {Array.from(String(value), (char, index) =>
        /\d/.test(char) && view.text.sprites[`${set}:${char}`] ? (
          <Sp key={index} id={`${set}:${char}`} h={h} />
        ) : (
          <b key={index} className="sep" style={{ fontSize: h * 0.7 }}>
            {char}
          </b>
        )
      )}
    </span>
  );
}

export function Fit({
  as: Tag = "span",
  max,
  tall,
  tight,
  className,
  children,
}: Readonly<{
  as?: "span" | "b" | "div" | "em" | "p";
  max: number;
  tall?: boolean;
  tight?: boolean;
  className?: string;
  children: ReactNode;
}>) {
  const ref = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    const element = ref.current;
    if (!element) return;
    const fit = () => {
      element.style.transform = "";
      if (tight) element.style.marginRight = "";
      const size = tall ? element.scrollHeight : element.scrollWidth;
      if (size <= max) return;
      element.style.transform = `scale(${max / size})`;
      if (tight) element.style.marginRight = `${max - size}px`;
    };
    fit();
    document.fonts?.ready.then(fit).catch(() => undefined);
  });
  return (
    <Tag ref={ref as never} className={className}>
      {children}
    </Tag>
  );
}

export const random = (index: number, key: number, seed: number) => {
  const value =
    Math.sin((index + 1) * 12.9898 + (key + 1) * 78.233 + seed * 3.71) *
    43758.5453;
  return value - Math.floor(value);
};

const SHARD_COLORS = ["#ff3ec8", "#ff8a1e", "#46e4ff", "#2b5bff", "#e8132a"];

export function Shards({
  count,
  seed,
}: Readonly<{ count: number; seed: number }>) {
  return (
    <div className="shd" aria-hidden="true">
      {Array.from({ length: count }, (_, index) => {
        const r = (key: number) => random(index, key, seed);
        return (
          <b
            key={index}
            style={
              {
                "--x": `${6 + r(1) * 88}%`,
                "--y": `${18 + r(2) * 78}%`,
                "--s": `${6 + r(3) * 11}px`,
                "--c": SHARD_COLORS[index % SHARD_COLORS.length],
                "--a": `${r(4) * 360}deg`,
                "--t": `${13 + r(5) * 9}s`,
                "--d": `-${r(6) * 20}s`,
              } as CSSProperties
            }
          />
        );
      })}
    </div>
  );
}

export function Tip({
  className,
  shards = 5,
  seed,
  bare,
  children,
}: Readonly<{
  className?: string;
  bare?: boolean;
  shards?: number;
  seed?: number;
  children: ReactNode;
}>) {
  return (
    <div className="p3r-src p3r-tip on" hidden>
      <i className="tca" />
      {bare ? (
        children
      ) : (
        <div className={cn("k4", className)}>
          <Shards count={shards} seed={seed ?? (className?.length ?? 0) + 3} />
          {children}
        </div>
      )}
    </div>
  );
}

export function TipHead({
  title,
  side,
}: Readonly<{ title: ReactNode; side?: ReactNode }>) {
  return (
    <div className="k4h">
      <i />
      <b>{title}</b>
      {side ? <span>{side}</span> : null}
    </div>
  );
}

export function EmptyPlate({ text, max }: { text: string; max: number }) {
  return (
    <div className="epl">
      <Fit as="b" max={max}>
        {text}
      </Fit>
    </div>
  );
}
