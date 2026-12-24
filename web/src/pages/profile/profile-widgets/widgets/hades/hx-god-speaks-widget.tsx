import { useEffect, useState, type CSSProperties } from "react";
import type { WidgetProps } from "../widget-props";
import { GODLIST, GOD_COLOR, NO_PICKS_GOD_COUNT } from "./hades-constants";
import { lineParts, plainLine } from "./hades-text";
import { portraitRect } from "./hades-portrait";
import { HadesWidget, type HadesView } from "./hades-widget";
import { godRank } from "./hx-favorite-god-widget";

const FALLBACK_COLOR = [255, 214, 49] as const;
const ROTATE_MS = 9000;
const FADE_MS = 260;
const BOX_ART = { w: 755, h: 357 };
const CARD_HEIGHT = 352;
const WIDE = {
  width: 860,
  box: 540,
  x: 8,
  fs: 18,
  nameFs: 26,
  titleFs: 12,
  maxLen: 190,
  portrait: { faceX: 200, faceY: 112, scale: 0.95, height: CARD_HEIGHT },
};
const SMALL = {
  width: 568,
  box: 404,
  x: 4,
  fs: 14,
  nameFs: 19,
  titleFs: 9.5,
  maxLen: 140,
  portrait: { faceX: 170, faceY: 100, scale: 0.8, height: CARD_HEIGHT },
};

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
  const cfg = size === "3x2" ? WIDE : SMALL;
  const top = godRank(sample)[0];
  const lines = top && top.n > 0 ? linesThatFit(view, top.id, cfg.maxLen) : [];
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
  const color = GOD_COLOR[top.id] ?? FALLBACK_COLOR;
  const portrait = portraitRect(top.id, cfg.portrait);
  const fromCenter = (x: number) => `calc(50% + ${x - cfg.width / 2}px)`;
  const sc = cfg.box / BOX_ART.w;
  const bh = Math.round(BOX_ART.h * sc);
  const dialogue = U("dialogue");
  return (
    <>
      <div
        className="gs-bg"
        style={{
          background: `radial-gradient(ellipse at 22% 70%, rgba(${color.join(",")},.26), transparent 62%),#0d0b0e`,
        }}
      />
      <img
        className="gs-port"
        src={I(`god:${top.id}`)}
        alt=""
        style={{
          left: fromCenter(portrait.left),
          bottom: CARD_HEIGHT - portrait.top - portrait.height,
          width: portrait.width,
          height: portrait.height,
        }}
      />
      <div
        className="gs-box"
        style={{
          left: fromCenter(cfg.width - cfg.x - cfg.box),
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
          <span className="nm" style={{ fontSize: cfg.nameFs }}>
            {text.R("god", top.id)}
          </span>
          <span className="tt f-ui" style={{ fontSize: cfg.titleFs }}>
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

export function HxGodSpeaksWidget(props: Readonly<WidgetProps>) {
  return (
    <HadesWidget
      {...props}
      type="g_hades_god_speaks"
      label={label}
      render={render}
    />
  );
}
