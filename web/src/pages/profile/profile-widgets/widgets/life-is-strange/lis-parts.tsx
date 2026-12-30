import {
  useEffect,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
} from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import { useLisView } from "./lis-widget";
import { textLanguage } from "./lis-game-text";
import {
  MIN_NOTE_WIDTH,
  NARROW_NOTE_WIDTH,
  THIN_NOTE_WIDTH,
  bookBox,
  isTall,
  noteWidth,
  type Desk,
} from "./lis-geometry";

const FADE_MS = 170;
const REVEAL_MS = 560;
const SEED_SPREAD = 7919;
const SEED_OFFSET = 17;
const LEHMER_FACTOR = 16807;
const LEHMER_MODULUS = 2147483647;
const DRIFT = 0.9;
const MIN_STEP_PX = 5;
const STEP_RANGE_PX = 13;
const BOOK_BLEED_PX = 10;
const BOOK_LEFT_PX = 7;
const BOOK_TOP_PX = 7;
const LEAF_BLEED_PX = 6;
const LEAF_LEFT_PX = 4;
const LEAF_HEIGHT_PX = 362;
const LEAF_ART_PX = 360;
const NOTE_TUCK_PX = 30;

export function ragged(
  w: number,
  h: number,
  seed: number,
  [t, r, b, l]: [number, number, number, number]
): CSSProperties {
  let q = seed * SEED_SPREAD + SEED_OFFSET;
  const random = () => {
    q = (q * LEHMER_FACTOR) % LEHMER_MODULUS;
    return q / LEHMER_MODULUS;
  };
  const points: [number, number][] = [];
  const run = (length: number, add: (p: number, v: number) => void) => {
    let p = 0;
    let v = random();
    while (p < length) {
      add(p, v);
      v = Math.max(0, Math.min(1, v + (random() - 0.5) * DRIFT));
      p += MIN_STEP_PX + random() * STEP_RANGE_PX;
    }
  };
  run(w, (p, v) => points.push([p, t * v]));
  run(h, (p, v) => points.push([w - r * v, p]));
  run(w, (p, v) => points.push([w - p, h - b * v]));
  run(h, (p, v) => points.push([l * v, h - p]));
  const path = points
    .map(([x, y]) => `${x.toFixed(1)}px ${y.toFixed(1)}px`)
    .join(",");
  return { clipPath: `polygon(${path})` };
}

export function useSpriteStyle() {
  const { art, data } = useLisView();
  return (id: string): CSSProperties | null => {
    const rect = data.sp[id];
    if (!rect) return null;
    const [atlas, x, y, w, h] = rect;
    const size = data.as[atlas];
    const src = art.src(atlas);
    if (!size || !src) return null;
    const [width, height] = size;
    return {
      backgroundImage: `url(${JSON.stringify(src)})`,
      backgroundPosition: `${((x / (width - w)) * 100).toFixed(3)}% ${((y / (height - h)) * 100).toFixed(3)}%`,
      backgroundSize: `${((width / w) * 100).toFixed(3)}% ${((height / h) * 100).toFixed(3)}%`,
      backgroundRepeat: "no-repeat",
    };
  };
}

export function Art({
  id,
  className,
  style,
}: Readonly<{ id: string; className?: string; style?: CSSProperties }>) {
  const { art, data } = useLisView();
  const sprite = useSpriteStyle();
  const rect = data.sp[id];
  if (rect) {
    const [, , , w, h] = rect;
    return (
      <img
        className={className}
        src={`data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='${w}' height='${h}'/%3E`}
        alt=""
        draggable={false}
        style={{ ...sprite(id), ...style }}
      />
    );
  }
  const src = art.src(id);
  if (!src) return null;
  return (
    <img
      className={className}
      src={src}
      alt=""
      draggable={false}
      style={style}
    />
  );
}

export function SceneArt({ index }: Readonly<{ index: number }>) {
  const { data } = useLisView();
  const sprite = useSpriteStyle();
  const scene = data.scn[index];
  return (
    <i className="lis-cvi" style={(scene && sprite(scene[2])) ?? undefined} />
  );
}

export function Book({
  desk,
  seed,
  offset = 0,
  photos,
  children,
}: Readonly<{
  desk: Desk;
  seed: number;
  offset?: number;
  photos?: boolean;
  children?: ReactNode;
}>) {
  const { w, h } = bookBox(desk);
  const width = w + BOOK_BLEED_PX;
  const height = h + BOOK_BLEED_PX;
  return (
    <div className="lis-bk">
      <i
        className="lis-u"
        style={{
          left: -6,
          top: 22,
          width: w + 12,
          height: h - 16,
          ...ragged(w + 12, h - 16, seed + 5, [0, 1.5, 2.5, 1.5]),
        }}
      />
      <i
        className="lis-u lis-v"
        style={{
          left: -5,
          top: 20,
          width: w + 11,
          height: h - 16,
          ...ragged(w + 11, h - 16, seed + 9, [0, 1.5, 2.5, 1]),
        }}
      />
      <div
        className="lis-pg"
        style={{
          width,
          height,
          ...ragged(width, height, seed, [0, 1.6, 2.4, 1.6]),
        }}
      >
        <Art
          id={photos ? "book_ph" : "book"}
          className="lis-pp"
          style={{ left: -offset }}
        />
        {children}
      </div>
    </div>
  );
}

export function BookStand({
  desk,
  tall,
  children,
}: Readonly<{ desk: Desk; tall?: boolean; children: ReactNode }>) {
  const { w, h } = bookBox(desk);
  const { k } = desk;
  const left = BOOK_LEFT_PX * k;
  const top = BOOK_TOP_PX * k + 1;
  return (
    <div
      className={cn("lis-bw", desk.spread ? "lis-two" : "lis-one", {
        "lis-roomy": tall,
      })}
      style={{
        width: w,
        height: h,
        transform: `translate(${left}px, ${top}px) scale(${k})`,
      }}
    >
      {children}
    </div>
  );
}

export function Leaf({
  from = 0,
  seed = 3,
}: Readonly<{ from?: number; seed?: number }>) {
  const { w } = useLisView();
  const start = Math.max(0, from);
  const width = w - start + LEAF_BLEED_PX;
  return (
    <div className="lis-lf" style={{ left: start - LEAF_LEFT_PX, width }}>
      <div style={ragged(width, LEAF_HEIGHT_PX, seed, [0, 0, 2.6, 0])}>
        <i />
        <i>
          <b />
        </i>
        <i />
      </div>
    </div>
  );
}

export function Note({
  desk,
  className,
  children,
}: Readonly<{ desk: Desk; className?: string; children: ReactNode }>) {
  const { w } = useLisView();
  const room = noteWidth(w, desk);
  if (room < MIN_NOTE_WIDTH) return null;
  const narrow = room < NARROW_NOTE_WIDTH;
  return (
    <>
      <Leaf from={Math.min(desk.width - NOTE_TUCK_PX, w - LEAF_ART_PX)} />
      <div
        className={cn("lis-sd", className, {
          "lis-nar": narrow,
          "lis-thin": room < THIN_NOTE_WIDTH,
        })}
        style={{
          left: desk.width + (narrow ? 8 : 14),
          width: room - (narrow ? 32 : 44),
        }}
      >
        {children}
      </div>
    </>
  );
}

export const Scratch = ({ kind }: Readonly<{ kind: 1 | 2 | 3 }>) => (
  <div className={`lis-sp lis-sp${kind}`}>
    <i />
    <i />
    <i />
  </div>
);

export const Selection = () => (
  <span className="lis-dr" aria-hidden="true">
    <i />
    <i />
    <i />
  </span>
);

export const Pen = () => <i className="lis-pen" aria-hidden="true" />;

export function Empty() {
  const { z, t } = useLisView();
  return (
    <>
      {isTall(z) ? <Leaf /> : <Scratch kind={2} />}
      <div className="lis-empty">
        <Pen />
        <span className="lis-wob">{t("widget_lis_nothing")}</span>
      </div>
    </>
  );
}

export function Tip({
  title,
  rows,
  notes,
}: Readonly<{
  title?: string;
  rows?: [string, string][];
  notes?: string[];
}>) {
  const { art } = useLisView();
  const { i18n } = useTranslation();
  const selection = (i: number) => art.src(`sel${i}`);
  const vars = {
    ...Object.fromEntries(
      [1, 2, 3].map((i) => [`--lis-sel${i}`, `url("${selection(i)}")`])
    ),
    "--lis-ad": `url("${art.src("ad")}")`,
  } as CSSProperties;
  return (
    <span className="lis-tip" role="tooltip" popover="manual">
      <span
        className="lis-tip__box"
        style={vars}
        data-lang={textLanguage(i18n.language)}
      >
        <Selection />
        <span className="lis-tip__text lis-wob">
          {title && <b>{title}</b>}
          {rows && rows.length > 0 && (
            <span className="lis-tip__rows">
              {rows.map(([label, value]) => (
                <span key={label}>
                  <span>{label}</span>
                  <span>{value}</span>
                </span>
              ))}
            </span>
          )}
          {notes?.map((note) => (
            <span key={note}>{note}</span>
          ))}
        </span>
        <i className="lis-tip__tail" />
      </span>
    </span>
  );
}

export const spoken = (
  title?: string,
  rows?: [string, string][],
  notes?: string[]
) =>
  [title, ...(rows ?? []).map((row) => row.join(" ")), ...(notes ?? [])]
    .filter(Boolean)
    .join(", ");

export function tipProps(label: string, index: number) {
  return {
    tabIndex: index ? -1 : 0,
    role: "img",
    "aria-label": label,
  } as const;
}

export function Arrow({
  step,
  disabled,
  onGo,
}: Readonly<{
  step: -1 | 1;
  disabled: boolean;
  onGo: (step: number) => void;
}>) {
  const { t } = useLisView();
  return (
    <button
      type="button"
      className={cn("lis-aw", { "lis-aw--left": step < 0 })}
      aria-label={t(step < 0 ? "widget_lis_previous" : "widget_lis_next")}
      disabled={disabled}
      onClick={() => onGo(step)}
    >
      <i className="lis-ar" />
    </button>
  );
}

export function Nav({
  index,
  length,
  label,
  onGo,
}: Readonly<{
  index: number;
  length: number;
  label: string;
  onGo: (step: number) => void;
}>) {
  return (
    <div className="lis-nav">
      <Arrow step={-1} disabled={index <= 0} onGo={onGo} />
      <span className="lis-wob">{label}</span>
      <Arrow step={1} disabled={index >= length - 1} onGo={onGo} />
    </div>
  );
}

export function usePage(initial: number, length: number) {
  const [picked, setPicked] = useState<number | null>(null);
  const index = Math.max(0, Math.min(length - 1, picked ?? initial));
  return [index, (step: number) => setPicked(index + step)] as const;
}

export function Fade({
  id,
  children,
}: Readonly<{ id: string; children: ReactNode }>) {
  const [old, setOld] = useState<{ id: string; node: ReactNode } | null>(null);
  const last = useRef({ id, node: children });
  if (last.current.id !== id) {
    setOld(last.current);
  }
  last.current = { id, node: children };

  useEffect(() => {
    if (!old) return;
    const timer = window.setTimeout(() => setOld(null), FADE_MS);
    return () => window.clearTimeout(timer);
  }, [old]);

  return (
    <>
      {old && old.id !== id && (
        <div key={old.id} className="lis-in" inert aria-hidden="true">
          {old.node}
        </div>
      )}
      <div key={id} className={cn("lis-in", { "lis-in--enter": old })}>
        {children}
      </div>
    </>
  );
}

export const coverRow = (width: number) => (width >= 250 ? "row" : "col");

export function Cover({
  back,
  shape,
  inset = 0,
  className,
  title,
  note,
  children,
}: Readonly<{
  back: ReactNode;
  shape: "spread" | "row" | "col";
  inset?: number;
  className?: string;
  title: string;
  note: string;
  children: ReactNode;
}>) {
  const { z } = useLisView();
  const [state, setState] = useState<"closed" | "going" | "open">("closed");

  useEffect(() => {
    if (state !== "going") return;
    const timer = window.setTimeout(() => setState("open"), REVEAL_MS);
    return () => window.clearTimeout(timer);
  }, [state]);

  return (
    <Fade id={state === "open" ? "open" : "cover"}>
      {state === "open" ? (
        children
      ) : (
        <>
          {back}
          <button
            type="button"
            className={cn("lis-cvr", `lis-cvr--${shape}`, className, {
              "lis-cvr--go": state === "going",
            })}
            style={inset ? { paddingRight: inset } : undefined}
            aria-label={`${title}. ${note}`}
            onClick={() => setState("going")}
          >
            <i className="lis-bf" />
            <span className="lis-ct2">
              {z !== "1x1" && <b className="lis-wob">{title}</b>}
              <small data-fitb="11">{note}</small>
            </span>
          </button>
        </>
      )}
    </Fade>
  );
}
