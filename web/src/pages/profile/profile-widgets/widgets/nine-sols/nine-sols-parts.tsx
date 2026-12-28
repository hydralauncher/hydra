import { useState, type CSSProperties, type ReactNode } from "react";
import cn from "classnames";
import { Picture, type PictureProps } from "../slot-game/stats-parts";
import { createTextFit } from "../slot-game/text-fit";

const COMIC = createTextFit({
  digit: 0.7,
  small: 0.68,
  capital: 0.7,
  chars: {
    "1": 0.32,
    ":": 0.28,
    "/": 0.41,
    ".": 0.36,
    ",": 0.28,
    " ": 0.43,
    "\u00a0": 0.43,
    i: 0.3,
    m: 0.81,
    w: 0.92,
    M: 0.81,
    O: 0.77,
    G: 0.76,
    S: 0.75,
    W: 0.92,
  },
});
const PLAIN = createTextFit({
  digit: 0.51,
  small: 0.51,
  capital: 0.51,
  chars: {},
});

interface LineProps {
  children: string;
  width: number;
  size: number;
  wraps?: boolean;
  className?: string;
}

/** Text in the game's comic font that shrinks to stay inside `width`. */
export function Comic({
  children,
  width,
  size,
  wraps = false,
  className,
}: Readonly<LineProps>) {
  const fit = wraps ? COMIC.fitWrapped : COMIC.fitFont;
  return (
    <span
      className={cn(
        "nine-sols-line",
        { "nine-sols-line--wraps": wraps },
        className
      )}
      style={{
        fontSize: fit(children, width, size),
        maxWidth: wraps ? width : undefined,
      }}
    >
      {children}
    </span>
  );
}

export const Label = (props: Readonly<LineProps>) => (
  <Comic {...props}>{props.children.toLocaleUpperCase()}</Comic>
);

/** The same in the game's plain font, for names and notes. */
export function Note({
  children,
  width,
  size,
  wraps = false,
  className,
}: Readonly<LineProps>) {
  const fit = wraps ? PLAIN.fitWrapped : PLAIN.fitFont;
  return (
    <span
      className={cn(
        "nine-sols-line nine-sols-line--plain",
        { "nine-sols-line--wraps": wraps },
        className
      )}
      style={{
        fontSize: fit(children, width, size),
        maxWidth: wraps ? width : undefined,
      }}
    >
      {children}
    </span>
  );
}

export const Backdrop = (props: Readonly<PictureProps>) => (
  <Picture {...props} className={cn("nine-sols-backdrop", props.className)} />
);

/** One cell of a sheet of equal cells, `width` wide. */
export function SheetCell({
  view,
  id,
  columns,
  rows,
  index,
  width,
  className,
  style,
}: Readonly<
  PictureProps & {
    columns: number;
    rows: number;
    index: number;
    width: number;
  }
>) {
  const item = view.art.item(id);
  const src = view.art.src(id);
  if (!item || !src) return null;
  const height = (width * (item.h / rows)) / (item.w / columns);
  const column = index % columns;
  const row = Math.floor(index / columns);
  return (
    <span
      className={cn("nine-sols-cell", className)}
      style={{
        width,
        height,
        backgroundImage: `url(${JSON.stringify(src)})`,
        backgroundSize: `${width * columns}px ${height * rows}px`,
        backgroundPosition: `${-width * column}px ${-height * row}px`,
        ...style,
      }}
    />
  );
}

/** Plays a one-row strip of frames, over and over or once. The first frame is the rest pose. */
export function Frames({
  view,
  id,
  count,
  width,
  seconds,
  plays = "loop",
  className,
}: Readonly<
  Omit<PictureProps, "style"> & {
    count: number;
    width: number;
    seconds: number;
    plays?: "loop" | "once" | "still";
  }
>) {
  const item = view.art.item(id);
  const src = view.art.src(id);
  if (!item || !src) return null;
  return (
    <span
      className={cn(
        "nine-sols-cell",
        { "nine-sols-frames": plays !== "still" },
        className
      )}
      style={
        {
          width,
          height: (width * item.h) / (item.w / count),
          backgroundImage: `url(${JSON.stringify(src)})`,
          backgroundSize: `${width * count}px 100%`,
          animationDuration: `${seconds}s`,
          animationIterationCount: plays === "once" ? 1 : "infinite",
          animationTimingFunction: `steps(${count})`,
          "--nine-sols-strip": `${-width * count}px`,
        } as CSSProperties
      }
    />
  );
}

const ROW_HEAD = { figureShare: 0.42, gap: 12, figureSize: 72, labelSize: 24 };
const COLUMN_LABEL_SIZE = 32;

/** The figure and its label: a column beside the art, or a row above it. */
export function Head({
  width,
  figure,
  label,
  note,
  size,
  isRow = false,
  className,
}: Readonly<{
  width: number;
  figure: string;
  label: string;
  note?: string;
  size: number;
  isRow?: boolean;
  className?: string;
}>) {
  const figureWidth = isRow ? width * ROW_HEAD.figureShare : width;
  const textWidth = isRow ? width - figureWidth - ROW_HEAD.gap : width;
  return (
    <div
      className={cn(
        "nine-sols-head",
        { "nine-sols-head--row": isRow },
        className
      )}
      style={{ width }}
    >
      <Comic
        width={figureWidth}
        size={isRow ? ROW_HEAD.figureSize : size}
        className="nine-sols-head__figure"
      >
        {figure}
      </Comic>
      <span className="nine-sols-head__text">
        <Label
          width={textWidth}
          size={isRow ? ROW_HEAD.labelSize : COLUMN_LABEL_SIZE}
          wraps={label.includes(" ")}
          className="nine-sols-head__label"
        >
          {label}
        </Label>
        {note && (
          <Note
            width={textWidth}
            size={18}
            wraps
            className="nine-sols-head__note"
          >
            {note}
          </Note>
        )}
      </span>
    </div>
  );
}

/** Art that plays its motion once on every click. */
export function Toy({
  label,
  className,
  children,
}: Readonly<{
  label: string;
  className?: string;
  children: (plays: "once" | "still") => ReactNode;
}>) {
  const [clicks, setClicks] = useState(0);
  return (
    <button
      type="button"
      className={cn("nine-sols-button nine-sols-toy", className, {
        "is-playing": clicks > 0,
      })}
      aria-label={label}
      onClick={() => setClicks((count) => count + 1)}
    >
      <span key={clicks} className="nine-sols-toy__art">
        {children(clicks > 0 ? "once" : "still")}
      </span>
    </button>
  );
}
