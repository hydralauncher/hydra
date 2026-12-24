import { useEffect, useState, type CSSProperties } from "react";
import type { WidgetProps } from "../widget-props";
import {
  GODLIST,
  GOD_COLOR,
  GOD_DIM,
  NO_PICKS_GOD_COUNT,
} from "./hades-constants";
import { lineParts, plainLine } from "./hades-text";
import { HadesWidget, type HadesView } from "./hades-widget";
import { godRank } from "./hx-favorite-god-widget";

const FALLBACK_COLOR = [255, 214, 49] as const;
const ROTATE_MS = 9000;
const FADE_MS = 260;
const BOX_ART = { w: 755, h: 357 };
const PORTRAIT_TOP = 4;
const WIDE = { fitW: 640, fitH: 560, box: 640, x: 8, left: 12, fs: 20 };
const SMALL = { fitW: 330, fitH: 430, box: 404, x: 4, left: 4, fs: 14 };
const MAX_LEN = { wide: 230, small: 140 };

const prefersReducedMotion = () =>
  typeof window !== "undefined" &&
  Boolean(window.matchMedia?.("(prefers-reduced-motion: reduce)").matches);

const shorten = (line: string, maxLen: number) => {
  const cut = line.slice(0, maxLen);
  const lastSpace = cut.lastIndexOf(" ");
  return `${lastSpace > 0 ? cut.slice(0, lastSpace) : cut}…`;
};

const linesThatFit = (
  { sample, text }: HadesView,
  godId: string,
  maxLen: number
) => {
  const fitting = text.heardLines(sample, godId, maxLen);
  if (fitting.length > 0) return fitting;
  const shortest = text
    .heardLines(sample, godId)
    .map(plainLine)
    .sort((a, b) => a.length - b.length)[0];
  return shortest ? [shorten(shortest, maxLen)] : [];
};

const label = ({ sample, text }: HadesView) => {
  const top = godRank(sample)[0];
  const first = top ? text.heardLines(sample, top.id)[0] : undefined;
  return first
    ? `${text.R("god", top.id)}: ${plainLine(first)}`
    : text.L("noPicks");
};

function GodLine({
  lines,
  style,
}: Readonly<{ lines: string[]; style: CSSProperties }>) {
  const [index, setIndex] = useState(0);
  const [out, setOut] = useState(false);
  const key = lines.join("\n");

  useEffect(() => {
    setIndex(0);
    setOut(false);
    if (lines.length < 2 || prefersReducedMotion()) return;
    let fade: number | undefined;
    const timer = window.setInterval(() => {
      setOut(true);
      fade = window.setTimeout(() => {
        setIndex((current) => (current + 1) % lines.length);
        setOut(false);
      }, FADE_MS);
    }, ROTATE_MS);
    return () => {
      window.clearInterval(timer);
      window.clearTimeout(fade);
    };
  }, [key]);

  const line = lines[index % lines.length] ?? "";
  return (
    <div className={out ? "gs-text out" : "gs-text"} style={style}>
      {lineParts(line).map((part, position) =>
        part.italic ? <i key={position}>{part.text}</i> : part.text
      )}
    </div>
  );
}

function render(view: HadesView) {
  const { sample, size, text, I, U } = view;
  const wide = size === "4x2";
  const top = godRank(sample)[0];
  const maxLen = wide ? MAX_LEN.wide : MAX_LEN.small;
  const lines = top && top.n > 0 ? linesThatFit(view, top.id, maxLen) : [];
  if (!top || lines.length === 0) {
    return (
      <div className="fg-none">
        <div className="syms">
          {GODLIST.slice(0, NO_PICKS_GOD_COUNT).map((id) => (
            <img key={id} src={I(`sym:${id}`)} alt="" />
          ))}
        </div>
        <div className="t f-title">{text.L("noPicks")}</div>
      </div>
    );
  }
  const cfg = wide ? WIDE : SMALL;
  const W = wide ? 1152 : 568;
  const H = 352;
  const [pw0, ph0] = GOD_DIM[top.id] ?? [560, 560];
  const fitScale = Math.min(cfg.fitW / pw0, cfg.fitH / ph0);
  const scale =
    ph0 * fitScale < H + 12
      ? Math.min((H + 12) / ph0, (W - 20) / pw0)
      : fitScale;
  const pw = Math.round(pw0 * scale);
  const ph = Math.round(ph0 * scale);
  const sc = cfg.box / BOX_ART.w;
  const bh = Math.round(BOX_ART.h * sc);
  const dialogue = U("dialogue");
  return (
    <>
      <img
        className="gs-port"
        src={I(`god:${top.id}`)}
        alt=""
        style={{
          left: cfg.left,
          bottom: H - PORTRAIT_TOP - ph,
          width: pw,
          height: ph,
        }}
      />
      <div
        className="gs-box"
        style={{
          right: cfg.x,
          bottom: 0,
          width: cfg.box,
          height: bh,
          backgroundImage: dialogue
            ? `url(${JSON.stringify(dialogue)})`
            : undefined,
        }}
      >
        <div
          className="gs-plate"
          style={{
            left: 64 * sc,
            top: 66 * sc,
            width: 278 * sc,
            height: 79 * sc,
          }}
        >
          <span className="nm" style={{ fontSize: wide ? 30 : 19 }}>
            {text.R("god", top.id)}
          </span>
          <span className="tt f-ui" style={{ fontSize: wide ? 13 : 9.5 }}>
            {text.godTitle(top.id)}
          </span>
        </div>
        <GodLine
          lines={lines}
          style={{
            left: 78 * sc,
            top: 160 * sc,
            width: 640 * sc,
            height: 146 * sc,
            fontSize: cfg.fs,
          }}
        />
        <img
          className="gs-arrow"
          src={U("dlgArrow")}
          alt=""
          style={{ right: 44 * sc, bottom: 50 * sc, width: 30 * sc }}
        />
      </div>
    </>
  );
}

function backdrop({ sample }: HadesView) {
  const top = godRank(sample)[0];
  if (!top?.n) return null;
  const color = GOD_COLOR[top.id] ?? FALLBACK_COLOR;
  return (
    <div
      className="gs-bg"
      style={{
        background: `radial-gradient(ellipse at 22% 70%, rgba(${color.join(",")},.26), transparent 62%),#0d0b0e`,
      }}
    />
  );
}

export function HxGodSpeaksWidget(props: Readonly<WidgetProps>) {
  return (
    <HadesWidget
      {...props}
      type="g_hades_god_speaks"
      label={label}
      render={render}
      backdrop={backdrop}
    />
  );
}
