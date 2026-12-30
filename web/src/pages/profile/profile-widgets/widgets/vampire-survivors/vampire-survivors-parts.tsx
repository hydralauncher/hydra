import {
  useLayoutEffect,
  useRef,
  type CSSProperties,
  type ReactNode,
} from "react";
import cn from "classnames";
import { useGameTip } from "../slot-game/game-tip-layer";
import type { Frame, SheetName } from "./vampire-survivors-names";
import type { VampireSurvivorsView } from "./vampire-survivors-widget";

const TIP = { host: "vs-host", tip: "vs-tipsrc", layer: "vs-tip-layer" };
const FRAMES = [
  "frame1-c4",
  "frame1-c2",
  "frame1-max",
  "frame4-c3",
  "frame5-c4",
  "frameB",
  "frameB-bold",
  "frameB-gold",
  "frameD",
  "select",
  "chest",
  "check-on",
  "check-off",
];
const WALK_MS = 600;
export const ONE_COLUMN_BELOW = 340;
export const SHORT_BELOW = 200;

export interface Surface {
  width: number;
  height: number;
}

const cssUrl = (src: string | undefined) =>
  src ? `url(${JSON.stringify(src)})` : "none";

export function Card({
  view,
  minWidth = 0,
  children,
}: Readonly<{
  view: VampireSurvivorsView;
  minWidth?: number;
  children: (surface: Surface) => ReactNode;
}>) {
  const ref = useRef<HTMLDivElement>(null);
  const { handlers, layer } = useGameTip(ref, false, TIP);
  const width = Math.max(view.box.w, minWidth);
  const zoom = view.box.w / width;
  const height = view.box.h / zoom;
  const frames = Object.fromEntries(
    FRAMES.map((name) => [
      `--vs-${name.toLowerCase()}`,
      cssUrl(view.art.src(`ui/${name}`)),
    ])
  );
  return (
    <div
      ref={ref}
      className="vs-root"
      style={
        {
          ...frames,
          width,
          height,
          transform: zoom < 1 ? `scale(${zoom})` : undefined,
        } as CSSProperties
      }
      {...handlers}
    >
      {children({ width, height })}
      {layer}
    </div>
  );
}

export function Panel({
  title,
  className,
  style,
  children,
}: Readonly<{
  title?: string;
  className?: string;
  style?: CSSProperties;
  children: ReactNode;
}>) {
  return (
    <div className={cn("vs-panel", className)} style={style}>
      {title && <span className="vs-title">{title}</span>}
      {children}
    </div>
  );
}

export const frameOf = (
  view: VampireSurvivorsView,
  sheet: SheetName,
  name: string
): Frame | null => view.names.atlas[sheet]?.[name] ?? null;

function sheetStyle(
  view: VampireSurvivorsView,
  sheet: SheetName,
  [x, y, w, h]: Frame,
  zoom: number,
  inset = 0
): CSSProperties {
  const id = sheet === "loot" ? "ui/loot" : `sheet/${sheet}`;
  const item = view.art.item(id);
  return {
    width: (w - inset * 2) * zoom,
    height: (h - inset * 2) * zoom,
    backgroundImage: cssUrl(view.art.src(id)),
    backgroundSize: item ? `${item.w * zoom}px ${item.h * zoom}px` : undefined,
    backgroundPosition: `${-(x + inset) * zoom}px ${-(y + inset) * zoom}px`,
  };
}

export function Sprite({
  view,
  sheet,
  name,
  zoom = 2,
  className,
  style,
}: Readonly<{
  view: VampireSurvivorsView;
  sheet: SheetName;
  name: string;
  zoom?: number;
  className?: string;
  style?: CSSProperties;
}>) {
  const frame = frameOf(view, sheet, name);
  const fallback = frameOf(view, "icons", "ui_QuestionMark");
  if (!frame && !fallback) return null;
  return (
    <span
      aria-hidden="true"
      className={cn("vs-sprite", className)}
      style={{
        ...(frame
          ? sheetStyle(view, sheet, frame, zoom)
          : sheetStyle(view, "icons", fallback!, 2)),
        ...style,
      }}
    />
  );
}

export function Fit({
  view,
  sheet,
  name,
  width,
  height,
  max = 9,
}: Readonly<{
  view: VampireSurvivorsView;
  sheet: SheetName;
  name: string;
  width: number;
  height: number;
  max?: number;
}>) {
  const frame = frameOf(view, sheet, name);
  let zoom = frame ? Math.min(width / frame[2], height / frame[3], max) : 1;
  if (zoom >= 1) zoom = Math.floor(zoom * 2) / 2;
  return <Sprite view={view} sheet={sheet} name={name} zoom={zoom} />;
}

export function Cover({
  view,
  sheet,
  name,
  width,
  height,
  inset = 0,
}: Readonly<{
  view: VampireSurvivorsView;
  sheet: SheetName;
  name: string;
  width: number;
  height: number;
  inset?: number;
}>) {
  const frame = frameOf(view, sheet, name);
  if (!frame) return null;
  const zoom = Math.max(
    width / (frame[2] - inset * 2),
    height / (frame[3] - inset * 2)
  );
  return (
    <span
      aria-hidden="true"
      className="vs-sprite vs-cover"
      style={sheetStyle(view, sheet, frame, zoom, inset)}
    />
  );
}

export function Walker({
  view,
  id,
  skin,
  width,
  height,
  max,
}: Readonly<{
  view: VampireSurvivorsView;
  id: string;
  skin: string | null;
  width: number;
  height: number;
  max: number;
}>) {
  const ref = useRef<HTMLSpanElement>(null);
  const skins = view.names.characters[id]?.[1] ?? {};
  const names = skins[skin ?? "DEFAULT"] ?? Object.values(skins)[0] ?? [];
  const frames = names
    .map((name) => frameOf(view, "chars", name))
    .filter((frame): frame is Frame => frame !== null);
  const boxWidth = Math.max(1, ...frames.map((frame) => frame[2]));
  const boxHeight = Math.max(1, ...frames.map((frame) => frame[3]));
  let zoom = Math.min(width / boxWidth, height / boxHeight, max);
  if (zoom >= 1) zoom = Math.floor(zoom);
  const walks = frames.length > 1 && max >= 3;
  const key = `${id}:${skin}:${zoom}:${walks}`;

  useLayoutEffect(() => {
    const element = ref.current?.firstElementChild;
    if (!walks || !element?.animate) return;
    const steps = [...frames, frames[0]].map(([x, y, w, h]) => ({
      width: `${w * zoom}px`,
      height: `${h * zoom}px`,
      backgroundPosition: `${-x * zoom}px ${-y * zoom}px`,
      easing: "steps(1, end)",
    }));
    const animation = element.animate(steps, {
      duration: WALK_MS,
      iterations: Infinity,
    });
    return () => animation.cancel();
  }, [key, frames.length]);

  if (!frames.length) {
    return <Sprite view={view} sheet="icons" name="ui_QuestionMark" zoom={3} />;
  }
  return (
    <span
      ref={ref}
      className="vs-walker"
      style={{ width: boxWidth * zoom, height: boxHeight * zoom }}
    >
      <Sprite view={view} sheet="chars" name={names[0]} zoom={zoom} />
    </span>
  );
}

export function Tipped({
  view,
  title,
  text,
  className,
  style,
  selected,
  onClick,
  children,
}: Readonly<{
  view: VampireSurvivorsView;
  title: string;
  text?: string;
  className?: string;
  style?: CSSProperties;
  selected?: boolean;
  onClick?: () => void;
  children: ReactNode;
}>) {
  return (
    <button
      type="button"
      className={cn("vs-host", className)}
      style={style}
      aria-label={text ? `${title}. ${text}` : title}
      aria-pressed={selected}
      onClick={onClick}
    >
      {children}
      <span className="vs-tipsrc" hidden>
        <span
          className="vs-tip"
          style={{ borderImageSource: cssUrl(view.art.src("ui/frame4-c3")) }}
        >
          <b>{title}</b>
          {text}
        </span>
      </span>
    </button>
  );
}

export function Line({
  view,
  icon,
  label,
  value,
  index = 0,
}: Readonly<{
  view: VampireSurvivorsView;
  icon: string;
  label: string;
  value: string;
  index?: number;
}>) {
  return (
    <div className="vs-row vs-in" style={{ animationDelay: `${index * 45}ms` }}>
      <span className="vs-row__icon">
        <Sprite view={view} sheet="icons" name={icon} />
      </span>
      <span className="vs-cut vs-dim">{label}</span>
      <span className="vs-gold vs-row__value">{value}</span>
    </div>
  );
}

export function packBoxes(
  count: number,
  width: number,
  height: number,
  gap: number,
  min: number,
  max: number,
  ratio: number
) {
  let best = { size: 0, columns: 1 };
  for (let columns = 1; columns <= count; columns += 1) {
    const rows = Math.ceil(count / columns);
    const size = Math.min(
      (width - gap * (columns - 1)) / columns,
      (height - gap * (rows - 1)) / rows / ratio
    );
    if (size > best.size) best = { size, columns };
  }
  return {
    columns: best.columns,
    size: Math.max(min, Math.min(max, Math.floor(best.size))),
  };
}
