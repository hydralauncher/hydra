import {
  useId,
  useLayoutEffect,
  useRef,
  type CSSProperties,
  type ReactNode,
} from "react";
import cn from "classnames";
import type { FontData, SheetData } from "./geometry-dash-names";
import type { IconColors, IconKind } from "./geometry-dash-data";
import type { GeometryDashView } from "./geometry-dash-widget";

const SAFE_TOP_PX = 40;
const MAX_SCALE = 1.6;
const ENTER_MS = 420;
const ENTER_STEP_MS = 40;
const ENTER_STEPS = 10;
const SILHOUETTE = 36;
const OUTLINE = 8;
const OWNED_GREY = 175;
const DARK_LUMA = 40;

export const round = (value: number) => Math.round(value * 100) / 100;

function useEntrance() {
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const layer = ref.current;
    if (!layer || typeof IntersectionObserver === "undefined") return;
    layer.style.opacity = "0";
    const observer = new IntersectionObserver((entries) => {
      if (!entries.some((entry) => entry.isIntersecting)) return;
      observer.disconnect();
      layer.style.opacity = "";
      Array.from(layer.children).forEach((child, index) => {
        child.animate?.(
          [
            { opacity: 0, translate: "0 8px" },
            { opacity: 1, translate: "0 0" },
          ],
          {
            duration: ENTER_MS,
            delay: Math.min(index, ENTER_STEPS) * ENTER_STEP_MS,
            easing: "cubic-bezier(.2, .7, .3, 1)",
            fill: "backwards",
          }
        );
      });
    });
    observer.observe(layer);
    return () => {
      observer.disconnect();
      layer.style.opacity = "";
    };
  }, []);
  return ref;
}

export function Stage({
  view,
  width,
  height,
  anchor = "center",
  background,
  children,
  onArrow,
  onEscape,
}: Readonly<{
  view: GeometryDashView;
  width: number;
  height: number;
  anchor?: "center" | "bottom";
  background: ReactNode;
  children: ReactNode;
  onArrow?: (step: number) => void;
  onEscape?: () => void;
}>) {
  const layer = useEntrance();
  const { box, scale } = view;
  const total = Math.min(
    (box.w * scale) / width,
    Math.max(box.h * scale - SAFE_TOP_PX, 1) / height,
    MAX_SCALE
  );
  const fit = total / scale;
  const stageWidth = box.w / fit;
  const stageHeight = box.h / fit;
  const free = stageHeight - height;
  const top =
    anchor === "bottom"
      ? free
      : Math.max(free / 2, Math.min(SAFE_TOP_PX / total, free));

  return (
    <div
      className="gd-stage"
      style={{
        width: stageWidth,
        height: stageHeight,
        transform: `scale(${fit})`,
      }}
      onKeyDown={(event) => {
        if (event.key === "Escape") onEscape?.();
        if (!onArrow) return;
        if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
        event.preventDefault();
        event.stopPropagation();
        onArrow(event.key === "ArrowLeft" ? -1 : 1);
      }}
    >
      {background}
      <div
        ref={layer}
        className="gd-stage__layer"
        style={{ width, height, top, left: (stageWidth - width) / 2 }}
      >
        {children}
      </div>
    </div>
  );
}

export function Backdrop({
  view,
  image,
  color,
}: Readonly<{ view: GeometryDashView; image: string; color: string }>) {
  return (
    <div
      className="gd-backdrop"
      style={{
        backgroundColor: color,
        backgroundImage: `url(${view.art.src(image)})`,
      }}
    />
  );
}

type Sheet = keyof GeometryDashView["names"]["sheets"];

export function spriteSize(
  view: GeometryDashView,
  sheet: Sheet,
  name: string,
  height: number
) {
  const data: SheetData = view.names.sheets[sheet];
  const [, , w, h] = data.pos[name] ?? [0, 0, 1, 1];
  return { width: round((w * height) / h), height };
}

export function Sprite({
  view,
  sheet = "atlas",
  name,
  height,
  width,
  style,
}: Readonly<{
  view: GeometryDashView;
  sheet?: Sheet;
  name: string;
  height: number;
  width?: number;
  style?: CSSProperties;
}>) {
  const data = view.names.sheets[sheet];
  const found = data.pos[name];
  if (!found) return null;
  const [x, y, w, h] = found;
  const ky = height / h;
  const kx = width === undefined ? ky : width / w;
  return (
    <span
      className="gd-sprite"
      style={{
        width: round(w * kx),
        height,
        backgroundImage: `url(${view.art.src(sheet)})`,
        backgroundPosition: `${round(-x * kx)}px ${round(-y * ky)}px`,
        backgroundSize: `${round(data.W * kx)}px ${round(data.H * ky)}px`,
        ...style,
      }}
    />
  );
}

const MARKS: Record<string, { glyph: string; below?: boolean }> = {
  "\u0300": { glyph: "`" },
  "\u0301": { glyph: "," },
  "\u0302": { glyph: "^" },
  "\u0303": { glyph: "~" },
  "\u0308": { glyph: "^" },
  "\u0327": { glyph: ",", below: true },
};

const BOX_LETTERS = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
const boxes = new WeakMap<FontData, { top: number; bottom: number }>();

function fontBox(font: FontData) {
  const known = boxes.get(font);
  if (known) return known;
  let top = Number.MAX_SAFE_INTEGER;
  let bottom = 0;
  for (const letter of BOX_LETTERS) {
    const glyph = font.chars[letter];
    if (!glyph) continue;
    top = Math.min(top, glyph[5]);
    bottom = Math.max(bottom, glyph[5] + glyph[3]);
  }
  const box = { top, bottom };
  boxes.set(font, box);
  return box;
}

interface Placed {
  glyph: FontData["chars"][string];
  x: number;
  y: number;
  k: number;
}

function layoutText(font: FontData, text: string) {
  const placed: Placed[] = [];
  const box = fontBox(font);
  let x = 0;
  let previous = "";
  for (const letter of text) {
    const [base, ...marks] = letter.normalize("NFD");
    const known = font.chars[base] ? base : "?";
    const glyph = font.chars[known] ?? font.chars[" "];
    if (previous) x += font.kern[previous + known] ?? 0;
    if (glyph[2]) placed.push({ glyph, x: x + glyph[4], y: glyph[5], k: 1 });
    for (const mark of marks) {
      const spec = MARKS[mark];
      const sign = spec && font.chars[spec.glyph];
      if (!sign) continue;
      const k = 0.62;
      const top = spec.below
        ? glyph[5] + glyph[3] - sign[3] * k * 0.35
        : Math.min(glyph[5], box.bottom) - sign[3] * k * 0.55;
      placed.push({
        glyph: sign,
        x: x + glyph[4] + (glyph[2] - sign[2] * k) / 2,
        y: top,
        k,
      });
    }
    x += glyph[6];
    previous = known;
  }
  return { placed, width: x, box };
}

export function Text({
  view,
  children,
  px,
  font = "big_font",
  max,
  className,
  style,
}: Readonly<{
  view: GeometryDashView;
  children: string;
  px: number;
  font?: "big_font" | "gold_font";
  max?: number;
  className?: string;
  style?: CSSProperties;
}>) {
  const data = view.names.fonts[font];
  const { placed, width, box } = layoutText(data, children);
  let k = px / data.size;
  if (max && width * k > max) k = max / width;
  const src = view.art.src(font);
  return (
    <span
      className={cn("gd-text", className)}
      role="img"
      aria-label={children}
      style={{
        width: round(width * k),
        height: round((box.bottom - box.top) * k),
        ...style,
      }}
    >
      {placed.map(({ glyph: [gx, gy, gw, gh], x, y, k: own }, index) => (
        <span
          key={index}
          style={{
            left: round(x * k),
            top: round((y - box.top) * k),
            width: round(gw * k * own),
            height: round(gh * k * own),
            backgroundImage: `url(${src})`,
            backgroundPosition: `${round(-gx * k * own)}px ${round(-gy * k * own)}px`,
            backgroundSize: `${round(data.W * k * own)}px ${round(data.H * k * own)}px`,
          }}
        />
      ))}
    </span>
  );
}

export function Button({
  label,
  onClick,
  pressed,
  className,
  style,
  children,
}: Readonly<{
  label: string;
  onClick: () => void;
  pressed?: boolean;
  className?: string;
  style?: CSSProperties;
  children?: ReactNode;
}>) {
  return (
    <button
      type="button"
      className={cn("gd-button", className)}
      aria-label={label}
      aria-pressed={pressed}
      onClick={onClick}
      style={style}
    >
      {children}
    </button>
  );
}

export function Bar({
  view,
  width,
  fraction,
  color,
  text,
  px,
  label,
  children,
}: Readonly<{
  view: GeometryDashView;
  width: number;
  fraction: number;
  color: string;
  text: string;
  px: number;
  label: string;
  children?: ReactNode;
}>) {
  const filled = Math.min(Math.max(fraction, 0), 1);
  return (
    <div
      className="gd-bar"
      style={{ width }}
      role="progressbar"
      aria-label={label}
      aria-valuenow={Math.round(filled * 100)}
      aria-valuemin={0}
      aria-valuemax={100}
    >
      <div
        className="gd-bar__fill"
        style={{ width: round((width - 4) * filled), background: color }}
      />
      {children}
      <div className="gd-bar__text">
        <Text view={view} px={px}>
          {text}
        </Text>
      </div>
    </div>
  );
}

type Rgb = [number, number, number];

const luma = ([r, g, b]: Rgb) => 0.299 * r + 0.587 * g + 0.114 * b;

function Tint({
  id,
  fill,
  outline,
}: Readonly<{ id: string; fill: Rgb; outline: Rgb }>) {
  const channel = (index: number) => {
    const slope = (fill[index] - outline[index]) / (SILHOUETTE - OUTLINE);
    return { slope, intercept: (outline[index] - OUTLINE * slope) / 255 };
  };
  return (
    <svg className="gd-defs" aria-hidden="true">
      <filter id={id} colorInterpolationFilters="sRGB">
        <feComponentTransfer>
          <feFuncR type="linear" {...channel(0)} />
          <feFuncG type="linear" {...channel(1)} />
          <feFuncB type="linear" {...channel(2)} />
        </feComponentTransfer>
      </filter>
    </svg>
  );
}

export interface IconLook {
  filter: string;
  defs: ReactNode;
}

const rgbOf = (view: GeometryDashView, index: number): Rgb =>
  view.names.colors[index] ?? [255, 255, 255];

export function useIconLooks(
  view: GeometryDashView,
  colors: IconColors
): { player: IconLook; owned: IconLook } {
  const id = useId().replace(/[^a-zA-Z0-9]/g, "");
  const primary = rgbOf(view, colors.color1);
  const secondary = rgbOf(view, colors.color2);
  const dark: Rgb = [OUTLINE, OUTLINE, OUTLINE];
  const glow = rgbOf(
    view,
    colors.glowColor >= 0 ? colors.glowColor : colors.color2
  );
  const shadow = colors.glow
    ? ` drop-shadow(0 0 1px rgb(${glow.join(",")})) drop-shadow(0 0 1px rgb(${glow.join(",")}))`
    : "";
  return {
    player: {
      filter: `url(#gd-player-${id})${shadow}`,
      defs: (
        <Tint
          id={`gd-player-${id}`}
          fill={primary}
          outline={luma(primary) < DARK_LUMA ? secondary : dark}
        />
      ),
    },
    owned: {
      filter: `url(#gd-owned-${id})`,
      defs: (
        <Tint
          id={`gd-owned-${id}`}
          fill={[OWNED_GREY, OWNED_GREY, OWNED_GREY]}
          outline={dark}
        />
      ),
    },
  };
}

export function Icon({
  view,
  kind,
  id,
  size,
  look,
  label,
}: Readonly<{
  view: GeometryDashView;
  kind: IconKind;
  id: number;
  size: number;
  look?: IconLook;
  label?: string;
}>) {
  const { columns, kinds } = view.names.icons;
  const total = kinds[kind]?.count ?? columns;
  const index = Math.min(Math.max(id, 1), total) - 1;
  const rows = Math.ceil(total / columns);
  return (
    <span
      className="gd-sprite"
      role={label ? "img" : undefined}
      aria-label={label}
      style={{
        width: size,
        height: size,
        backgroundImage: `url(${view.art.src(`iconkit_sil_${kind}`)})`,
        backgroundPosition: `${-(index % columns) * size}px ${-Math.floor(index / columns) * size}px`,
        backgroundSize: `${columns * size}px ${rows * size}px`,
        filter: look?.filter,
      }}
    />
  );
}
