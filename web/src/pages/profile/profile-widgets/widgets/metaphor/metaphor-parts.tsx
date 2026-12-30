import type { CSSProperties, ReactNode } from "react";
import cn from "classnames";
import type { MetaphorView } from "./metaphor-view";

export const RED_BRUSH = ["br:m1", "br:m2", "br:m3", "br:m4"];

export const spriteSize = (view: MetaphorView, key: string) => {
  const sprite = view.data.sprites[key];
  return sprite ? { w: sprite[3], h: sprite[4] } : null;
};

const spriteKey = (view: MetaphorView, key: string) =>
  view.isPt && view.data.sprites[`${key}@pt-BR`] ? `${key}@pt-BR` : key;

export function Sprite({
  view,
  id,
  h,
  className,
  style,
}: Readonly<{
  view: MetaphorView;
  id: string;
  h: number;
  className?: string;
  style?: CSSProperties;
}>) {
  const sprite = view.data.sprites[spriteKey(view, id)];
  if (!sprite) return null;
  const [sheet, x, y, w, height] = sprite;
  const sheetId = view.data.sheets[sheet];
  const item = view.art.item(sheetId);
  const src = view.art.src(sheetId);
  if (!item || !src) return null;
  const zoom = h / height;
  return (
    <i
      className={cn("mf-sp", className)}
      style={{
        width: +(w * zoom).toFixed(1),
        height: h,
        backgroundImage: `url(${JSON.stringify(src)})`,
        backgroundSize: `${(item.w * zoom).toFixed(1)}px ${(item.h * zoom).toFixed(1)}px`,
        backgroundPosition: `${(-x * zoom).toFixed(1)}px ${(-y * zoom).toFixed(1)}px`,
        ...style,
      }}
    />
  );
}

export function FitSprite({
  view,
  id,
  w,
  h,
  className,
}: Readonly<{
  view: MetaphorView;
  id: string;
  w: number;
  h: number;
  className?: string;
}>) {
  const size = spriteSize(view, spriteKey(view, id));
  if (!size) return null;
  const zoom = Math.min(w / size.w, h / size.h);
  return (
    <Sprite
      view={view}
      id={id}
      h={+(size.h * zoom).toFixed(1)}
      className={className}
    />
  );
}

export function Digits({
  view,
  value,
  set,
  h,
  className,
}: Readonly<{
  view: MetaphorView;
  value: string | number;
  set: string;
  h: number;
  className?: string;
}>) {
  return (
    <span className={cn("mf-dg", className)}>
      {Array.from(String(value)).map((char, index) =>
        /\d/.test(char) ? (
          <Sprite key={index} view={view} id={`${set}:${char}`} h={h} />
        ) : (
          <b key={index} className="mf-sep" style={{ fontSize: h * 0.62 }}>
            {char}
          </b>
        )
      )}
    </span>
  );
}

export const digitsAspect = (view: MetaphorView, value: string, set: string) =>
  Array.from(value).reduce((sum, char) => {
    const size = spriteSize(view, `${set}:${char}`);
    return sum + (size ? size.w / size.h : 0.4);
  }, 0);

export const Word = ({
  view,
  word,
  h,
  className,
}: Readonly<{
  view: MetaphorView;
  word: string;
  h: number;
  className?: string;
}>) => (
  <span className={cn("mf-wd", className)}>
    <Sprite view={view} id={`w:${word}`} h={h} />
  </span>
);

export function Boil({
  view,
  keys = RED_BRUSH,
  h,
  className,
  seconds = 0.13,
  style,
}: Readonly<{
  view: MetaphorView;
  keys?: string[];
  h: number;
  className?: string;
  seconds?: number;
  style?: CSSProperties;
}>) {
  const size = spriteSize(view, keys[0]);
  if (!size) return null;
  return (
    <span
      className={cn("mf-boil", `mf-b${keys.length}`, className)}
      style={
        {
          width: +((size.w * h) / size.h).toFixed(1),
          height: h,
          "--mf-bd": `${seconds}s`,
          ...style,
        } as CSSProperties
      }
    >
      {keys.map((key, index) => (
        <Sprite
          key={key}
          view={view}
          id={key}
          h={h}
          className="mf-bf"
          style={{ animationDelay: `calc(var(--mf-bd) * -${index})` }}
        />
      ))}
    </span>
  );
}

export const Grain = () => <i className="mf-gr" />;

export function EmptyPlate({
  view,
  text,
  width,
}: Readonly<{ view: MetaphorView; text: string; width: number }>) {
  return (
    <div className="mf-epl">
      <Boil view={view} h={46} className="mf-epb" />
      <b data-mw={width}>{text}</b>
    </div>
  );
}

export function Tip({ view, children }: Readonly<TipProps>) {
  if (view.isEditing) return null;
  return <span className="mf-tip">{children}</span>;
}

interface TipProps {
  view: MetaphorView;
  children: ReactNode;
}

export const hostProps = (view: MetaphorView, label: string) =>
  view.isEditing
    ? {}
    : { tabIndex: 0, role: "group", "aria-label": label, "data-mf": "" };

export function HoverBrush({ view }: Readonly<{ view: MetaphorView }>) {
  return <Boil view={view} h={52} className="mf-hbr" />;
}
