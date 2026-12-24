import {
  useEffect,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
} from "react";
import cn from "classnames";
import { useReducedMotion } from "@renderer/hooks/use-reduced-motion";
import { fitFont, fitLines } from "./re7-layout";
import type { Re7Layout, Re7View } from "./re7-widget";

const DIGIT_ART_PX = 200;
const DIGIT_GAP = -0.02;
const ONE_GAP = 0.03;
const SLASH_GAP = 0.13;
/** The label font is taller than the scratched digits it stands in for. */
const FALLBACK_TEXT_SCALE = 0.8;
const LINE_HEIGHT = 1.3;
const BAR_STAGGER_S = 0.08;
const TALLY_GROUP = 5;
const TALLY_GROUP_GAP_STEPS = 0.7;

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
  view,
  id,
  at = [0.5, 0.5],
  zoom = 1,
}: Readonly<
  Pick<PictureProps, "view" | "id"> & {
    at?: readonly [x: number, y: number];
    zoom?: number;
  }
>) => (
  <span className="re7-full">
    <Picture
      view={view}
      id={id}
      className="re7-backdrop"
      style={{
        objectPosition: `${at[0] * 100}% ${at[1] * 100}%`,
        width: `${zoom * 100}%`,
        height: `${zoom * 100}%`,
        left: `${(1 - zoom) * at[0] * 100}%`,
        top: `${(1 - zoom) * at[1] * 100}%`,
      }}
    />
  </span>
);

const SIDES = {
  left: ["90deg", "x"],
  right: ["270deg", "x"],
  top: ["180deg", "y"],
  foot: ["0deg", "y"],
} as const;

/** Darkness from one side. Each stop is px from that side, then opacity. */
export function Shade({
  from,
  stops,
}: Readonly<{
  from: keyof typeof SIDES;
  stops: readonly (readonly [px: number, opacity: number])[];
}>) {
  const [angle, axis] = SIDES[from];
  const colors = stops.map(
    ([px, opacity]) =>
      `rgb(0 0 0 / ${opacity}) calc(var(--re7-edge-${axis}) + ${px}px)`
  );
  return (
    <span
      className="re7-full"
      style={{ background: `linear-gradient(${angle}, ${colors.join(", ")})` }}
    />
  );
}

/** The darkness behind the text at the left of a card. */
export const LeftShade = ({ view }: Readonly<{ view: Re7View }>) => (
  <Shade
    from="left"
    stops={[
      [0, 0.95],
      [view.box.w * 0.38, 0.8],
      [view.box.w * 0.7, 0],
    ]}
  />
);

export const TopShade = ({ height }: Readonly<{ height: number }>) => (
  <Shade
    from="top"
    stops={[
      [0, 0.88],
      [height * 0.55, 0.66],
      [height, 0],
    ]}
  />
);

export const FootShade = ({ height }: Readonly<{ height: number }>) => (
  <Shade
    from="foot"
    stops={[
      [height * 0.3, 0.94],
      [height, 0],
    ]}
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

/** The flashlight. With `isHeld` it points where the pointer is. */
export function Torch({
  x,
  y,
  reach,
  isHeld = false,
}: Readonly<{ x: number; y: number; reach: number; isHeld?: boolean }>) {
  const ref = useRef<HTMLSpanElement>(null);
  const isReducedMotion = useReducedMotion();
  const isFollowing = isHeld && !isReducedMotion;

  useEffect(() => {
    const torch = ref.current;
    const card = torch?.closest<HTMLElement>(".re7-fit");
    if (!isFollowing || !torch || !card) return;
    const follow = (event: PointerEvent) => {
      const area = card.getBoundingClientRect();
      const left = (event.clientX - area.left) / area.width;
      const top = (event.clientY - area.top) / area.height;
      torch.style.setProperty("--re7-aim-x", `${left * 100}%`);
      torch.style.setProperty("--re7-aim-y", `${top * 100}%`);
    };
    const release = () => {
      torch.style.removeProperty("--re7-aim-x");
      torch.style.removeProperty("--re7-aim-y");
    };
    card.addEventListener("pointermove", follow);
    card.addEventListener("pointerleave", release);
    return () => {
      release();
      card.removeEventListener("pointermove", follow);
      card.removeEventListener("pointerleave", release);
    };
  }, [isFollowing]);

  return (
    <span
      ref={ref}
      className={cn("re7-full re7-torch", isFollowing && "re7-torch--held")}
      style={
        {
          "--re7-rest-x": `${x}%`,
          "--re7-rest-y": `${y}%`,
          "--re7-reach": `${reach}px`,
        } as CSSProperties
      }
    />
  );
}

type Tone = "bone" | "blood";
type Align = "left" | "center" | "right";

const isSlash = (char: string) => char === "/";

interface PlaceProps {
  x: number;
  y: number;
  w: number;
  align?: Align;
}

const readDigits = (view: Re7View, text: string, tone: Tone) =>
  Array.from(text).map((char, index) => {
    const id = `digit/${tone}-${isSlash(char) ? "1" : char}`;
    const item = view.art.item(id);
    let gap = char === "1" ? ONE_GAP : DIGIT_GAP;
    if (isSlash(char) || text[index + 1] === "/") gap = SLASH_GAP;
    const em = item ? item.w / DIGIT_ART_PX : 0;
    return { key: `${index}${char}`, char, id, em, gap };
  });

const digitsEm = (digits: ReturnType<typeof readDigits>) =>
  digits.reduce((sum, { em, gap }) => sum + em + gap, 0);

/** How wide a scratched figure is at its full height. */
export const scratchWidth = (view: Re7View, text: string, height: number) =>
  digitsEm(readDigits(view, text, "blood")) * height;

/** A figure in the digits scratched on the game's own cards. */
export function Scratch({
  view,
  text,
  x,
  y,
  w: width,
  height,
  tone = "bone",
  align = "left",
}: Readonly<
  PlaceProps & {
    view: Re7View;
    text: string;
    height: number;
    tone?: Tone;
  }
>) {
  const [hasFailed, setHasFailed] = useState(false);
  const chars = readDigits(view, text, tone);
  if (hasFailed || chars.some(({ em }) => !em)) {
    return (
      <Words
        x={x}
        y={y}
        w={width}
        h={height}
        size={height * FALLBACK_TEXT_SCALE}
        align={align}
      >
        {text}
      </Words>
    );
  }
  const size = Math.min(height, width / digitsEm(chars));
  return (
    <span
      className={`re7-scratch re7-to-${align}`}
      style={{ left: x, top: y, width, height }}
    >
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

interface WordsProps extends PlaceProps {
  children: string;
  size: number;
  /** How many lines the text may take before it gets smaller. */
  lines?: number;
  h?: number;
  spacing?: number;
  isCaps?: boolean;
  className?: string;
}

/** Text in the game's label font that shrinks to stay in its place. */
export function Words({
  children,
  x,
  y,
  w,
  size,
  lines = 1,
  h = size * LINE_HEIGHT * lines,
  spacing = 0,
  align = "left",
  isCaps = false,
  className,
}: Readonly<WordsProps>) {
  const text = isCaps ? children.toLocaleUpperCase() : children;
  return (
    <span
      className={cn(`re7-words re7-to-${align}`, className)}
      style={{ left: x, top: y, width: w, height: h }}
    >
      <span
        style={{
          fontSize:
            lines > 1
              ? fitLines(text, w, size, lines, spacing)
              : fitFont(text, w, size, spacing),
          letterSpacing: spacing ? `${spacing}em` : undefined,
          whiteSpace: lines > 1 ? "normal" : "nowrap",
        }}
      >
        {text}
      </span>
    </span>
  );
}

export const Label = (props: Readonly<Omit<WordsProps, "isCaps">>) => (
  <Words {...props} isCaps />
);

/** One scratch on the wall for each, in groups of five. */
export function Tally({
  view,
  count,
  x,
  y,
  height,
  step,
}: Readonly<{
  view: Re7View;
  count: number;
  x: number;
  y: number;
  height: number;
  step: number;
}>) {
  const id = "digit/bone-1";
  const item = view.art.item(id);
  if (!item) return null;
  const width = (item.w / DIGIT_ART_PX) * height;
  return Array.from({ length: count }, (_, index) => (
    <Picture
      key={index}
      view={view}
      id={id}
      className="re7-prop re7-tally"
      style={{
        left:
          x +
          step * index +
          step * TALLY_GROUP_GAP_STEPS * Math.floor(index / TALLY_GROUP),
        top: y,
        width,
        height,
      }}
    />
  ));
}

export function Bar({
  share,
  isTop,
  index,
  ...place
}: Readonly<{
  share: number;
  isTop: boolean;
  index: number;
  left: number;
  top: number;
  width: number;
  height: number;
}>) {
  return (
    <span className="re7-bar" style={place}>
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

const NARROW = { w: 180, h: 168, text: 17, isLastResort: true };

/** Only the number and its label, for cards too narrow for the others. */
export const narrowLayout = <T,>(
  scene: (view: Re7View) => ReactNode,
  number: (value: T, view: Re7View) => ReactNode,
  label: (value: T, view: Re7View) => string
): Re7Layout<T> => ({
  ...NARROW,
  render: (value, view) => (
    <>
      {scene(view)}
      <span className="re7-full re7-dark" />
      {number(value, view)}
      <Label x={8} y={98} w={164} size={17} lines={3} align="center">
        {label(value, view)}
      </Label>
    </>
  ),
});

/** Where the number of a narrow card goes. */
export const NARROW_NUMBER = {
  x: 10,
  y: 16,
  w: 160,
  height: 78,
  align: "center",
} as const;
