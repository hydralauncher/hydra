import { useState, type CSSProperties } from "react";
import cn from "classnames";
import { fitFont } from "./re7-layout";
import type { Re7View } from "./re7-widget";

const DIGIT_ART_PX = 200;
const DIGIT_GAP = -0.02;
const ONE_GAP = 0.05;
const SLASH_GAP = 0.13;
const LABEL_SPACING = 0.1;
/** The label font is taller than the scratched digits it stands in for. */
const FALLBACK_TEXT_SCALE = 0.8;
const BAR_STAGGER_S = 0.08;
export const TALLY_GROUP = 5;
export const TALLY_GROUP_GAP_STEPS = 0.7;

interface PictureProps {
  view: Re7View;
  id: string;
  className?: string;
  style?: CSSProperties;
  onError?: () => void;
}

/** One picture at its own size, or at the size its class or style sets. */
export function Picture({
  view,
  id,
  className,
  style,
  onError,
}: Readonly<PictureProps>) {
  const item = view.art.item(id);
  if (!item) return null;
  const large = view.art.src(`${id}@2x`);
  return (
    <img
      className={className}
      src={view.art.src(id)}
      srcSet={`${view.art.src(id)} 1x, ${large} 2x`}
      width={item.w}
      height={item.h}
      alt=""
      draggable={false}
      style={style}
      onError={onError}
    />
  );
}

/** A picture that fills the card. `at` is the part that stays in view. */
export const Backdrop = ({
  at,
  className,
  ...props
}: Readonly<Omit<PictureProps, "style"> & { at?: string }>) => (
  <Picture
    {...props}
    className={cn("re7-backdrop", className)}
    style={at ? { objectPosition: at } : undefined}
  />
);

/** An object on the table, with the middle of the object at x, y. */
export function Prop({
  view,
  id,
  x,
  y,
  scale,
  turn,
}: Readonly<{
  view: Re7View;
  id: string;
  x: number;
  y: number;
  scale: number;
  turn?: number;
}>) {
  const item = view.art.item(id);
  const anchor = view.anchors[id];
  if (!item || !anchor) return null;
  const [centreX, centreY] = anchor;
  return (
    <Picture
      view={view}
      id={id}
      className="re7-prop"
      style={{
        left: x - centreX * scale,
        top: y - centreY * scale,
        width: item.w * scale,
        height: item.h * scale,
        transformOrigin: `${centreX * scale}px ${centreY * scale}px`,
        rotate: turn ? `${turn}deg` : undefined,
      }}
    />
  );
}

/** The dark around the beam of the flashlight. */
export const Torch = ({
  x,
  y,
  reach,
  fails = false,
}: Readonly<{ x: string; y: string; reach: number; fails?: boolean }>) => (
  <>
    <span
      className="re7-torch"
      style={
        {
          "--re7-x": x,
          "--re7-y": y,
          "--re7-reach": `${reach}px`,
        } as CSSProperties
      }
    />
    {fails && <span className="re7-blackout" />}
  </>
);

type Tone = "bone" | "blood";

const isSlash = (char: string) => char === "/";

/** A figure in the digits scratched on the game's own cards. */
export function Scratch({
  view,
  text,
  height,
  width,
  tone = "bone",
  className,
}: Readonly<{
  view: Re7View;
  text: string;
  height: number;
  width: number;
  tone?: Tone;
  className?: string;
}>) {
  const [hasFailed, setHasFailed] = useState(false);
  const chars = Array.from(text).map((char, index) => {
    const id = `digit/${tone}-${isSlash(char) ? "1" : char}`;
    const item = view.art.item(id);
    let gap = char === "1" ? DIGIT_GAP + ONE_GAP : DIGIT_GAP;
    if (isSlash(char) || text[index + 1] === "/") gap = SLASH_GAP;
    const em = item ? item.w / DIGIT_ART_PX : 0;
    return { key: `${index}${char}`, char, id, em, gap };
  });
  if (hasFailed || chars.some(({ em }) => !em)) {
    return (
      <Label
        className={cn("re7-scratch-text", className)}
        width={width}
        size={height * FALLBACK_TEXT_SCALE}
      >
        {text}
      </Label>
    );
  }
  const em = chars.reduce((sum, { em: w, gap }) => sum + w + gap, 0);
  const size = Math.min(height, width / em);
  return (
    <span className={cn("re7-scratch", className)} style={{ height: size }}>
      {chars.map(({ key, char, id, em: w, gap }) => (
        <Picture
          key={key}
          view={view}
          id={id}
          onError={() => setHasFailed(true)}
          className={isSlash(char) ? "re7-scratch__slash" : undefined}
          style={{ height: size, width: w * size, marginRight: gap * size }}
        />
      ))}
    </span>
  );
}

interface LineProps {
  children: string;
  width: number;
  size: number;
  className?: string;
  spacing?: number;
}

/** Text in the game's label font that shrinks to stay on one line. */
export const Line = ({
  children,
  width,
  size,
  className,
  spacing = 0,
}: Readonly<LineProps>) => (
  <span
    className={cn("re7-line", className)}
    style={{
      fontSize: fitFont(children, width, size, spacing),
      letterSpacing: spacing ? `${spacing}em` : undefined,
    }}
  >
    {children}
  </span>
);

export const Label = ({ children, ...props }: Readonly<LineProps>) => (
  <Line spacing={LABEL_SPACING} {...props}>
    {children.toLocaleUpperCase()}
  </Line>
);

/** Text that wraps, for labels that would get too small on one line. */
export const Note = ({
  children,
  size,
  className,
}: Readonly<Pick<LineProps, "children" | "size" | "className">>) => (
  <span
    className={cn("re7-line re7-note", className)}
    style={{ fontSize: size }}
  >
    {children}
  </span>
);

/** One scratch on the wall for each, in groups of five. */
export function Tally({
  view,
  count,
  height,
  step,
  tone,
  className,
}: Readonly<{
  view: Re7View;
  count: number;
  height: number;
  step: number;
  tone: Tone;
  className?: string;
}>) {
  const id = `digit/${tone}-1`;
  const item = view.art.item(id);
  const width = item ? (item.w / DIGIT_ART_PX) * height : 0;
  return (
    <span className={cn("re7-tally", className)}>
      {Array.from({ length: count }, (_, index) => (
        <Picture
          key={index}
          view={view}
          id={id}
          style={{
            width,
            height,
            marginRight:
              step -
              width +
              ((index + 1) % TALLY_GROUP ? 0 : step * TALLY_GROUP_GAP_STEPS),
          }}
        />
      ))}
    </span>
  );
}

export function Bar({
  share,
  isTop,
  index,
}: Readonly<{ share: number; isTop: boolean; index: number }>) {
  return (
    <span className="re7-bar">
      <span
        className={cn({ "re7-bar--top": isTop })}
        style={{
          width: `max(3px, ${Math.min(1, share) * 100}%)`,
          animationDelay: `${(index * BAR_STAGGER_S).toFixed(2)}s`,
        }}
      />
    </span>
  );
}
