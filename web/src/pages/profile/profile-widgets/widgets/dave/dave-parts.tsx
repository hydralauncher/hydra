import { Fragment, type CSSProperties, type ReactNode } from "react";
import cn from "classnames";
import { fitFont, fitWrapped, snapScale } from "./dave-layout";
import type { DaveView } from "./dave-widget";

interface PictureProps {
  view: DaveView;
  id: string;
  className?: string;
  style?: CSSProperties;
}

/** One picture of the game at its own size, or at the size its class sets. */
export function Picture({
  view,
  id,
  className,
  style,
}: Readonly<PictureProps>) {
  const item = view.art.item(id);
  if (!item) return null;
  return (
    <img
      className={className}
      src={view.art.src(id)}
      width={item.w}
      height={item.h}
      alt=""
      draggable={false}
      style={style}
    />
  );
}

export function Backdrop({
  className,
  ...props
}: Readonly<Omit<PictureProps, "style">>) {
  return <Picture {...props} className={cn("dave-backdrop", className)} />;
}

/** Pixel art, as large as it can be drawn evenly inside `width` × `height`. */
export function PixelIcon({
  view,
  id,
  width,
  height,
  maxScale = 2,
  className,
}: Readonly<
  Omit<PictureProps, "style"> & {
    width: number;
    height: number;
    maxScale?: number;
  }
>) {
  const item = view.art.item(id);
  const scale = item
    ? snapScale(Math.min(width / item.w, height / item.h, maxScale))
    : 1;
  return (
    <span className={cn("dave-icon", className)} style={{ width, height }}>
      {item && (
        <Picture
          view={view}
          id={id}
          className="dave-pixels"
          style={{ width: item.w * scale, height: item.h * scale }}
        />
      )}
    </span>
  );
}

/** A cell of a sheet: the columns are the items, the second row is unlit. */
export function SheetCell({
  view,
  id,
  columns,
  column,
  isLit,
  scale,
  className,
  style,
}: Readonly<
  PictureProps & {
    columns: number;
    column: number;
    isLit: boolean;
    scale: number;
  }
>) {
  const item = view.art.item(id);
  const src = view.art.src(id);
  if (!item || !src) return null;
  const width = (item.w / columns) * scale;
  const height = (item.h / 2) * scale;
  return (
    <span
      className={cn("dave-cell dave-pixels", className)}
      style={{
        width,
        height,
        backgroundImage: `url(${JSON.stringify(src)})`,
        backgroundSize: `${width * columns}px ${height * 2}px`,
        backgroundPosition: `${-width * column}px ${isLit ? 0 : -height}px`,
        ...style,
      }}
    />
  );
}

/** Plays a one-row strip of frames. */
export function Frames({
  view,
  id,
  count,
  scale,
  seconds,
  className,
}: Readonly<
  Omit<PictureProps, "style"> & {
    count: number;
    scale: number;
    seconds: number;
  }
>) {
  const item = view.art.item(id);
  const src = view.art.src(id);
  if (!item || !src) return null;
  const width = item.w * scale;
  return (
    <span
      className={cn("dave-frames dave-pixels", className)}
      style={
        {
          width: width / count,
          height: item.h * scale,
          backgroundImage: `url(${JSON.stringify(src)})`,
          backgroundSize: `${width}px 100%`,
          animationDuration: `${seconds}s`,
          animationTimingFunction: `steps(${count})`,
          "--dave-strip": `${-width}px`,
        } as CSSProperties
      }
    />
  );
}

interface LineProps {
  children: string;
  width: number;
  size: number;
  wraps?: boolean;
  className?: string;
}

/** Text in the game's font that shrinks to stay inside `width`. */
export function Line({
  children,
  width,
  size,
  wraps = false,
  className,
}: Readonly<LineProps>) {
  const fit = wraps ? fitWrapped : fitFont;
  return (
    <span
      className={cn("dave-line", { "dave-line--wraps": wraps }, className)}
      style={{ fontSize: fit(children, width, size) }}
    >
      {wraps
        ? children.split(" ").map((word, index) => (
            <Fragment key={index}>
              {index > 0 && " "}
              <span className="dave-line__word">{word}</span>
            </Fragment>
          ))
        : children}
    </span>
  );
}

export const Label = ({ className, ...props }: Readonly<LineProps>) => (
  <Line
    {...props}
    className={cn("dave-label", className)}
    children={props.children.toLocaleUpperCase()}
  />
);

export const delay = (seconds: number): CSSProperties => ({
  animationDelay: `${seconds.toFixed(2)}s`,
});

export function Meter({
  share,
  className,
  wait = 0,
}: Readonly<{ share: number; className?: string; wait?: number }>) {
  return (
    <span className={cn("dave-meter", className)}>
      <span style={{ width: `${Math.min(1, share) * 100}%`, ...delay(wait) }} />
    </span>
  );
}

/** The figure on the left, the things it counts on the right. */
export function Tally({
  width,
  figure,
  label,
  note,
  size,
  wraps,
  extra,
}: Readonly<{
  width: number;
  figure: string;
  label: string;
  note?: string;
  size: number;
  wraps: boolean;
  extra?: ReactNode;
}>) {
  const inner = width - 24;
  return (
    <div className="dave-tally" style={{ width }}>
      <Line width={inner - 6} size={size} className="dave-hero">
        {figure}
      </Line>
      {extra}
      <Label
        width={inner}
        size={wraps ? 20 : 26}
        wraps={wraps}
        className="dave-tally__label"
      >
        {label}
      </Label>
      {note && (
        <Line
          width={inner}
          size={wraps ? 17 : 20}
          wraps={wraps}
          className="dave-tally__note"
        >
          {note}
        </Line>
      )}
    </div>
  );
}
