import {
  useLayoutEffect,
  useRef,
  type CSSProperties,
  type ReactNode,
} from "react";
import cn from "classnames";
import { useSheet } from "./persona-5-royal-atlas";
import { useGame } from "./persona-5-royal-game";
import type { SpriteRect } from "./persona-5-royal-names";

const MIN_FONT_SHARE = 0.45;
const RANSOM_STYLES = 5;
const RANSOM_TURN = { steps: 13, middle: 6 };
const RANSOM_GROW = { steps: 5, middle: 2, share: 0.07 };
const RANSOM_CHAR_EM = 0.78;
const RANSOM_MIN_SIZE = 11;
const RANSOM_PADDING_CHARS = 4;
const HASH_SEED = 2166136261;
const HASH_PRIME = 16777619;
const HASH_STEP = 2654435761;
const HASH_MIX = 1597334677;
const MARK_SHARE = 0.8;
const TEXT_SIZE = 16;
const TEXT_CHAR_EM = 0.55;

export const vars = (values: Record<string, string | number>) =>
  values as CSSProperties;

export interface SpriteSize {
  h?: number;
  w?: number;
  fit?: readonly [w: number, h: number];
}

const sizeOf = (
  [, , , w, h]: SpriteRect,
  { w: width, h: height, fit }: SpriteSize
) => {
  if (fit) {
    const share = Math.min(fit[0] / w, fit[1] / h);
    return { w: w * share, h: h * share };
  }
  if (width !== undefined && height !== undefined) {
    return { w: width, h: height };
  }
  if (width !== undefined) return { w: width, h: (h * width) / w };
  const size = height ?? h;
  return { w: (w * size) / h, h: size };
};

const textSize = (text: string, { w, h, fit }: SpriteSize) => {
  const room = fit?.[0] ?? w;
  const most = fit?.[1] ?? h ?? TEXT_SIZE;
  return room === undefined
    ? most
    : Math.min(most, room / (text.length * TEXT_CHAR_EM));
};

interface SpriteProps extends SpriteSize {
  id: string;
  tint?: string;
  text?: string;
  className?: string;
  style?: CSSProperties;
}

export function Sprite({
  id,
  tint,
  text,
  className,
  style,
  ...size
}: Readonly<SpriteProps>) {
  const { sprite, art } = useGame();
  const rect = sprite(id);
  const sheetId = rect ? `a${rect[0]}` : "";
  const item = art.item(sheetId);
  const src = item ? art.src(sheetId) : undefined;
  const sheet = useSheet(src);
  if (!rect || !item || !src || sheet === "failed") {
    if (!text) return null;
    return (
      <span
        className={cn("p5r-sprite-text", className)}
        style={{ fontSize: textSize(text, size), color: tint, ...style }}
      >
        {text}
      </span>
    );
  }
  const [, x, y, w, h] = rect;
  const { w: width, h: height } = sizeOf(rect, size);
  const [zoomX, zoomY] = [width / w, height / h];
  const image = sheet === "loading" ? undefined : `url(${JSON.stringify(src)})`;
  const area = `${item.w * zoomX}px ${item.h * zoomY}px`;
  const place = `${-x * zoomX}px ${-y * zoomY}px`;
  const paint: CSSProperties = tint
    ? {
        backgroundColor: image && tint,
        maskImage: image,
        maskSize: area,
        maskPosition: place,
      }
    : {
        backgroundImage: image,
        backgroundSize: area,
        backgroundPosition: place,
      };
  return (
    <i
      className={cn("p5r-sprite", className)}
      style={{ width, height, ...paint, ...style }}
    />
  );
}

export function useArtUrl(id: string) {
  const { art } = useGame();
  const src = art.src(id);
  return src ? `url(${JSON.stringify(src)})` : undefined;
}

const isDigit = (char: string) => char >= "0" && char <= "9";

export function Digits({
  value,
  set,
  h,
}: Readonly<{ value: string | number; set: string; h: number }>) {
  return (
    <span className="p5r-digits">
      {Array.from(String(value)).map((char, index) =>
        isDigit(char) ? (
          <Sprite
            key={index}
            id={`${set}:${char}`}
            h={h}
            text={char}
            style={vars({ "--d": index })}
          />
        ) : (
          <b
            key={index}
            className="p5r-digits__mark"
            style={{ fontSize: h * MARK_SHARE }}
          >
            {char}
          </b>
        )
      )}
    </span>
  );
}

export function Figures({
  value,
  h,
  tint,
}: Readonly<{ value: string | number; h: number; tint?: string }>) {
  return (
    <span className="p5r-figures">
      {Array.from(String(value)).map((char, index) =>
        isDigit(char) ? (
          <Sprite key={index} id={`pd:${char}`} h={h} tint={tint} text={char} />
        ) : (
          <b key={index}>{char}</b>
        )
      )}
    </span>
  );
}

const hash = (text: string) =>
  Array.from(text).reduce(
    (sum, char) => Math.imul(sum ^ (char.codePointAt(0) ?? 0), HASH_PRIME),
    HASH_SEED
  ) >>> 0;

export const ransomSize = (text: string, width: number, max: number) =>
  Math.max(
    RANSOM_MIN_SIZE,
    Math.min(max, (width / text.length - RANSOM_PADDING_CHARS) / RANSOM_CHAR_EM)
  );

export function Ransom({
  children,
  size,
}: Readonly<{ children: string; size: number }>) {
  let seed = hash(children);
  let count = 0;
  return (
    <span className="p5r-ransom" style={{ fontSize: size }}>
      {children.split(" ").map((word, wordIndex) => (
        <span key={wordIndex} className="p5r-ransom__word">
          {Array.from(word).map((char, index) => {
            count += 1;
            seed =
              Math.imul(seed ^ Math.imul(count, HASH_STEP), HASH_MIX) >>> 0;
            const turn =
              ((seed >>> 5) % RANSOM_TURN.steps) - RANSOM_TURN.middle;
            const grow =
              1 +
              (((seed >>> 9) % RANSOM_GROW.steps) - RANSOM_GROW.middle) *
                RANSOM_GROW.share;
            const isCapital = count === 1 || seed % 3 === 0;
            return (
              <i
                key={index}
                className={`p5r-ransom__char--${seed % RANSOM_STYLES}`}
                style={{ transform: `rotate(${turn}deg) scale(${grow})` }}
              >
                {isCapital ? char.toUpperCase() : char}
              </i>
            );
          })}
        </span>
      ))}
    </span>
  );
}

export function FitText({
  children,
  as: Tag = "span",
  className,
  style,
}: Readonly<{
  children: ReactNode;
  as?: "span" | "b";
  className?: string;
  style?: CSSProperties;
}>) {
  const ref = useRef<HTMLSpanElement>(null);
  useLayoutEffect(() => {
    const line = ref.current;
    if (!line) return;
    line.style.zoom = "1";
    const share = line.clientWidth / Math.max(line.scrollWidth, 1);
    if (share < 1) line.style.zoom = String(Math.max(share, MIN_FONT_SHARE));
  });
  return (
    <Tag ref={ref} className={cn("p5r-fit-text", className)} style={style}>
      {children}
    </Tag>
  );
}

export const CardLabel = ({ children }: Readonly<{ children: ReactNode }>) => (
  <span className="p5r-label">{children}</span>
);

export const Banner = ({ children }: Readonly<{ children: string }>) => (
  <div className="p5r-banner">
    <FitText as="b">{children}</FitText>
  </div>
);
