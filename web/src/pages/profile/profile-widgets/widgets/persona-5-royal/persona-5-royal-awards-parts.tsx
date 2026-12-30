import {
  useEffect,
  useLayoutEffect,
  useRef,
  type CSSProperties,
  type ReactNode,
} from "react";
import cn from "classnames";
import { useSettledSheets } from "./persona-5-royal-atlas";
import { useGame } from "./persona-5-royal-game";
import {
  drawGlyphs,
  glyphsWidth,
  inkRatio,
  readGlyphs,
} from "./persona-5-royal-ink";
import { Sprite, vars } from "./persona-5-royal-parts";

const FONT_SETS = ["h", "g"];
const LINE_ROOM_PX = 4;
const HALF = 0.5;
const HIGHLIGHT = { w: 452, room: 82, ms: 3700 };
const NUMBER_GAP = 2;
const COMMA = ",";
const DOT = ".";
const RIBBON_STEP = 760;
const RIBBON_EDGE = 600;
const RIBBON_HEIGHTS = [252, 292, 236, 274];
const FRAME_TILTS = [-5, 4, -3, 6];
const FRAME = { w: 176, h: 116 };
const STICKER = { zoom: 1.62, rise: 14 };
const REGISTRY_AWARD = 1;
const MAXIMUM_AWARD = 20;
const REGISTRY_BAR = {
  left: 9,
  top: 15,
  bottom: 29.5,
  rise: 0.054,
  drop: 0.024,
};
const CONDITION = { left: 893, top: 523, step: 30, maxWidth: 360 };
const VALUE_AT = { x: 1266, y: 622 };
const SMALL_ART = { w: 128, y: 638 };
const MAXIMUM = { x: 1152, w: 122, shift: 50 };
const PERCENT = { x: 1340, w: 140 };
const DIM = "#a0a0a0";
const INK = "#050505";
const GOLD = "#ffe100";
const STAR_DIGIT_STEP = 30;
const STAR_DIGIT_ROOM = 31;
const STAR_NUMBER = {
  back: 141,
  backPercent: 145,
  front: 148,
  frontPercent: 155,
};
const MIN_STAR_FILL = 0.14;

const LINE_PX = 30.5;

export interface Award {
  id: number;
  progress: number;
  goal: number;
  medals: number;
  isDone: boolean;
}

export const ribbonAt = (index: number) =>
  [
    index * RIBBON_STEP,
    RIBBON_HEIGHTS[(index + RIBBON_HEIGHTS.length) % RIBBON_HEIGHTS.length],
  ] as const;

export function InkLine({
  text,
  color,
  maxWidth,
  className,
  style,
}: Readonly<{
  text: string;
  color: string;
  maxWidth: number;
  className?: string;
  style?: CSSProperties;
}>) {
  const ref = useRef<HTMLCanvasElement>(null);
  const game = useGame();
  const settled = useSettledSheets();
  const glyphs = readGlyphs(game, text, LINE_PX, FONT_SETS);
  const natural = glyphsWidth(glyphs);
  const share = Math.min(1, maxWidth / Math.max(natural, 1));
  const width = natural * share + LINE_ROOM_PX;
  useLayoutEffect(() => {
    const canvas = ref.current;
    const context = canvas?.getContext("2d");
    if (!canvas || !context) return;
    const ratio = inkRatio(game.scale * HALF);
    canvas.width = Math.ceil(width * ratio);
    canvas.height = Math.ceil(LINE_PX * ratio);
    context.scale(ratio * share, ratio);
    context.imageSmoothingQuality = "high";
    drawGlyphs(context, game, glyphs, {
      x: LINE_ROOM_PX / 2,
      top: 0,
      h: LINE_PX,
      color,
    });
  }, [game, glyphs, width, share, color, settled]);
  return (
    <canvas
      ref={ref}
      className={cn("p5r-awards__line", className)}
      style={{ width, height: LINE_PX, ...style }}
    />
  );
}

export function Part({
  id,
  x,
  y,
  zoom = HALF,
  tint,
  text,
  className,
}: Readonly<{
  id: string;
  x: number;
  y: number;
  zoom?: number;
  tint?: string;
  text?: string;
  className?: string;
}>) {
  const { sprite } = useGame();
  const rect = sprite(id);
  if (!rect) return null;
  return (
    <Sprite
      id={id}
      w={rect[3] * zoom}
      h={rect[4] * zoom}
      tint={tint}
      text={text}
      className={cn("p5r-awards__part", className)}
      style={{ left: x, top: y }}
    />
  );
}

export function Highlight({
  text,
  maxWidth,
  className,
  style,
  children,
}: Readonly<{
  text: string;
  maxWidth: number;
  className: string;
  style: CSSProperties;
  children: ReactNode;
}>) {
  const ref = useRef<HTMLDivElement>(null);
  const game = useGame();
  const { highlight } = game.names.shapes;
  const natural = glyphsWidth(readGlyphs(game, text, LINE_PX, FONT_SETS));
  const width = Math.max(
    HIGHLIGHT.w,
    Math.min(natural, maxWidth) + HIGHLIGHT.room
  );
  useEffect(() => {
    const element = ref.current;
    if (!element || !highlight.length) return;
    const frames = [...highlight, highlight[0]].map((clipPath) => ({
      clipPath,
    }));
    const flicker = element.animate(frames, {
      duration: HIGHLIGHT.ms,
      iterations: Infinity,
    });
    return () => flicker.cancel();
  }, [highlight]);
  return (
    <div
      ref={ref}
      className={className}
      aria-hidden="true"
      style={{ width, clipPath: highlight[0], ...style }}
    >
      {children}
    </div>
  );
}

function useWidthOf(prefix: string, gap: number) {
  const { sprite } = useGame();
  return (char: string) => {
    const rect = sprite(`${prefix}${char}`) ?? sprite(`${prefix}${COMMA}`);
    return (rect?.[3] ?? 0) * HALF - gap;
  };
}

function PartRow({
  text,
  prefix,
  x,
  y,
  isCentered,
  gap,
  colorOf,
}: Readonly<{
  text: string;
  prefix: string;
  x: number;
  y: number;
  isCentered: boolean;
  gap: number;
  colorOf: (index: number) => string;
}>) {
  const widthOf = useWidthOf(prefix, gap);
  const chars = Array.from(text);
  const total = chars.reduce((sum, char) => sum + widthOf(char), 0);
  let left = isCentered ? x - total / 2 : x;
  return chars.map((char, index) => {
    const at = left;
    left += widthOf(char);
    return (
      <Part
        key={index}
        id={`${prefix}${char === DOT ? COMMA : char}`}
        className={char === DOT ? "is-dot" : undefined}
        x={at}
        y={y}
        tint={colorOf(index)}
        text={char}
      />
    );
  });
}

export function Ribbon({ awards }: Readonly<{ awards: readonly Award[] }>) {
  const { sprite } = useGame();
  const width = awards.length * RIBBON_STEP + RIBBON_EDGE * 2;
  const folds = Array.from({ length: awards.length + 2 }, (_, at) => at - 1);
  return (
    <>
      <svg
        className="p5r-awards__ribbon-shape"
        viewBox={`${-RIBBON_EDGE} 0 ${width} 760`}
        style={{ width }}
        aria-hidden="true"
      >
        {folds.map((fold) => {
          const [x, y] = ribbonAt(fold);
          const [, next] = ribbonAt(fold + 1);
          return (
            <g key={fold} transform={`translate(${x} 0)`}>
              <path
                fill="#c60f00"
                d={`M452 660 706 ${next - 10} 760 ${next - 78} 764 ${next + 20} 500 800 404 776Z`}
              />
              <path
                fill="#f51600"
                d={`M0 ${y - 78} 66 ${y - 34} 452 660 404 776 346 744 -8 ${y + 20}Z`}
              />
            </g>
          );
        })}
      </svg>
      {awards.map(({ id, isDone }, index) => {
        const [x, y] = ribbonAt(index);
        const rect = sprite(`a:${id}`);
        if (isDone && rect) {
          const w = rect[3] * STICKER.zoom;
          const h = rect[4] * STICKER.zoom;
          return (
            <Sprite
              key={id}
              id={`a:${id}`}
              w={w}
              h={h}
              className="p5r-awards__sticker"
              style={{ left: x - w / 2, top: y - h / 2 - STICKER.rise }}
            />
          );
        }
        return (
          <i
            key={id}
            className="p5r-awards__frame"
            style={{
              left: x - FRAME.w / 2,
              top: y - FRAME.h / 2,
              rotate: `${FRAME_TILTS[index % FRAME_TILTS.length]}deg`,
            }}
          >
            <Sprite id="w:fr" h={96} />
          </i>
        );
      })}
    </>
  );
}

function RegistryValue({ share }: Readonly<{ share: number }>) {
  const widthOf = useWidthOf("w:n", NUMBER_GAP);
  const digits = String(share);
  const total = Array.from(digits).reduce(
    (sum, char) => sum + widthOf(char),
    0
  );
  const right = REGISTRY_BAR.left + (PERCENT.w * share) / 100;
  const barTop = REGISTRY_BAR.top - REGISTRY_BAR.rise * share;
  const barBottom = REGISTRY_BAR.bottom + REGISTRY_BAR.drop * share;
  return (
    <>
      <svg
        className="p5r-awards__part"
        style={{ left: 1160, top: 617 }}
        width="180"
        height="46"
        viewBox="0 0 180 46"
        aria-hidden="true"
      >
        <path fill="#fff" d="M2 9 156 3 156 38 4 36Z" />
        <path fill={INK} d="M7 14 151 8 151 33 9 31Z" />
        <path
          fill="#ff2412"
          d={`M9 15 ${right} ${barTop} ${right} ${barBottom} 10 29.5Z`}
        />
      </svg>
      <PartRow
        text={digits}
        prefix="w:n"
        x={PERCENT.x}
        y={VALUE_AT.y}
        isCentered
        gap={NUMBER_GAP}
        colorOf={() => "#ffffff"}
      />
      <Part
        id="w:n%"
        x={PERCENT.x + total / 2 + NUMBER_GAP}
        y={SMALL_ART.y}
        zoom={0.36}
        tint="#ffffff"
        text="%"
      />
    </>
  );
}

function AwardValue({ award }: Readonly<{ award: Award }>) {
  const { sprite, say, number } = useGame();
  const { id, progress, goal, isDone } = award;
  const value = Math.min(progress, goal);
  if (id === REGISTRY_AWARD) {
    return <RegistryValue share={Math.floor((100 * value) / goal)} />;
  }
  if (goal === 1) {
    const mark = isDone ? "w:dn" : "w:un";
    const rect = sprite(mark);
    if (!rect) return null;
    const zoom = Math.min(HALF, SMALL_ART.w / rect[3]);
    return (
      <Part
        id={mark}
        x={VALUE_AT.x - (rect[3] * zoom) / 2}
        y={SMALL_ART.y - (rect[4] * zoom) / 2}
        zoom={zoom}
        text={isDone ? say("awards_completed") : undefined}
      />
    );
  }
  const isMaximum = id === MAXIMUM_AWARD;
  const own = number(value);
  const label = sprite("w:mx");
  const labelZoom = label ? Math.min(HALF, MAXIMUM.w / label[3]) : HALF;
  return (
    <>
      {isMaximum && label && (
        <Part
          id="w:mx"
          x={MAXIMUM.x}
          y={SMALL_ART.y - (label[4] * labelZoom) / 2}
          zoom={labelZoom}
          tint="#ffffff"
        />
      )}
      <PartRow
        text={isMaximum ? own : `${own}/${number(goal)}`}
        prefix="w:n"
        x={VALUE_AT.x + (isMaximum ? MAXIMUM.shift : 0)}
        y={VALUE_AT.y}
        isCentered
        gap={NUMBER_GAP}
        colorOf={(index) => (isDone || index >= own.length ? DIM : "#ffffff")}
      />
    </>
  );
}

export function AwardDetails({ award }: Readonly<{ award: Award }>) {
  const { table, say, number } = useGame();
  const { id, progress, goal, medals, isDone } = award;
  const lines = (table.conditions[id] ?? "")
    .replace("{n}", String(goal))
    .split("\n");
  const reward = isDone
    ? say("awards_completed")
    : say("awards_reward", { count: medals });
  return (
    <>
      <p className="p5r-awards__words">
        {[
          lines.map((line) => line.trim()).join(" "),
          say("awards_progress", {
            value: number(Math.min(progress, goal)),
            goal: number(goal),
          }),
          reward,
        ].join(" ")}
      </p>
      <div aria-hidden="true">
        <svg
          className="p5r-awards__part"
          style={{ left: 816, top: 396 }}
          width="600"
          height="310"
          viewBox="816 396 600 310"
        >
          <path
            fill={INK}
            d="M824 480 1282 480 1289 592 1388 584 1405 692 1128 675 1129 652 862 658Z"
          />
          <path
            fill={isDone ? "#141414" : INK}
            d="M1146 448 1341 434 1332 519 1148 517Z"
          />
          {!isDone && (
            <path fill="#fff" d="M1163 461 1327 444 1318 508 1166 513Z" />
          )}
          <path
            fill="#fff"
            d="M837 491 1277 491 1284 603 1379 594 1396 680 1138 667 1140 643 870 649Z"
          />
          <path
            fill={INK}
            d="M853 505 1267 502 1274 611 1374 602 1384 670 1145 659 1147 636 873 642Z"
          />
        </svg>
        <Part id="w:c2" x={851} y={444} tint={INK} />
        <Part id="w:c1" x={855} y={453} />
        <Part id="w:cd" x={862} y={459} />
        <Part id="w:rp" x={1147} y={408} />
        <Part id="w:rw" x={1155} y={413} />
        <i className="p5r-awards__spark is-first" />
        <i className="p5r-awards__spark is-second" />
        <i className="p5r-awards__spark is-third" />
        {isDone ? (
          <>
            <Part id="w:aq" x={1198} y={437} />
            <Part id="w:cl" x={958} y={560} className="p5r-awards__cleared" />
          </>
        ) : (
          <>
            <Part id="w:pm" x={1188} y={458} tint={INK} />
            <PartRow
              text={String(medals)}
              prefix="w:r"
              x={1232}
              y={459}
              isCentered={false}
              gap={1}
              colorOf={() => INK}
            />
          </>
        )}
        {lines.map((line, index) => (
          <InkLine
            key={index}
            text={line.trim()}
            color={isDone ? "#a3a3a3" : "#ffffff"}
            maxWidth={CONDITION.maxWidth}
            className="p5r-awards__part"
            style={{
              left: CONDITION.left,
              top: CONDITION.top + CONDITION.step * index,
            }}
          />
        ))}
        <AwardValue award={award} />
      </div>
    </>
  );
}

export function TotalStar({ share }: Readonly<{ share: number }>) {
  const percent = Math.floor(100 * share);
  const digits = Array.from(String(percent));
  const width = digits.length * STAR_DIGIT_ROOM;
  const color = percent >= 100 ? GOLD : "#ffffff";
  return (
    <>
      <Sprite id="w:st0" h={178} className="p5r-awards__part" />
      {percent > 0 && (
        <Sprite
          id="w:st1"
          h={152}
          className="p5r-awards__part p5r-awards__star-fill"
          style={vars({
            "--fill": Math.max(MIN_STAR_FILL, Math.sqrt(Math.min(1, share))),
          })}
        />
      )}
      <Part id="w:cp" x={112} y={48} />
      <Part id="w:cm" x={119} y={53} />
      {digits.map((digit, index) => (
        <Part
          key={`back${index}`}
          id={`w:b${digit}`}
          x={STAR_NUMBER.back + index * STAR_DIGIT_STEP}
          y={77}
          tint={INK}
        />
      ))}
      <Part id="w:b%" x={STAR_NUMBER.backPercent + width} y={99} tint={INK} />
      {digits.map((digit, index) => (
        <Part
          key={index}
          id={`w:p${digit}`}
          text={digit}
          x={STAR_NUMBER.front + index * STAR_DIGIT_STEP}
          y={84}
          tint={color}
        />
      ))}
      <Part
        id="w:p%"
        text="%"
        x={STAR_NUMBER.frontPercent + width}
        y={111}
        tint={color}
      />
    </>
  );
}
