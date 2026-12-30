import { useContext, type CSSProperties, type ReactNode } from "react";
import cn from "classnames";
import { CyberpunkCell, type CyberpunkView } from "./cyberpunk-widget";

const FRAME_ART = [
  "item-fg-red",
  "cell-bg-dark",
  "cell-bg-teal",
  "cell-fg-cy",
  "cell-fg-red",
  "tooltip-bg-tex",
  "pcell-bg",
  "pcell-fg",
];

export const useCell = () => {
  const cell = useContext(CyberpunkCell);
  return {
    w: cell?.size.w ?? 1,
    h: cell?.size.h ?? 1,
    settings: cell?.settings ?? {},
  };
};

export const art = (view: CyberpunkView, id: string) => view.art.src(id);

export const cssUrl = (view: CyberpunkView, id: string) => {
  const src = view.art.src(id);
  return src ? `url(${JSON.stringify(src)})` : "none";
};

export function Img({
  view,
  id,
  alt = "",
  className,
  style,
}: Readonly<{
  view: CyberpunkView;
  id: string;
  alt?: string;
  className?: string;
  style?: CSSProperties;
}>) {
  const src = view.art.src(id);
  if (!src) return null;
  return (
    <img
      key={src}
      className={className}
      src={src}
      alt={alt}
      draggable={false}
      style={style}
      onError={(event) => {
        event.currentTarget.style.visibility = "hidden";
      }}
    />
  );
}

export function Icon({
  view,
  id,
  width,
  height = width,
  className,
  style,
}: Readonly<{
  view: CyberpunkView;
  id: string;
  width: number;
  height?: number;
  className?: string;
  style?: CSSProperties;
}>) {
  return (
    <span
      className={cn("ico", className)}
      aria-hidden="true"
      style={
        {
          "--m": cssUrl(view, id),
          width,
          height,
          ...style,
        } as CSSProperties
      }
    />
  );
}

function Marks({ view }: Readonly<{ view: CyberpunkView }>) {
  const { w, h } = view.box;
  const tall = h > 260;
  return (
    <>
      <div className="tx" />
      {tall && (
        <>
          <Img
            view={view}
            id="cell2/m_l"
            className="mk"
            style={{
              left: 3,
              top: h * 0.34,
              height: h * 0.4,
              maxWidth: 16,
              objectFit: "cover",
              objectPosition: "left",
            }}
          />
          <Img
            view={view}
            id="cell2/m_r"
            className="mk b"
            style={{
              right: 3,
              top: 30,
              height: h * 0.3,
              maxWidth: 16,
              objectFit: "cover",
              objectPosition: "right",
            }}
          />
        </>
      )}
      {tall && w > 400 && (
        <Img
          view={view}
          id="cell2/m_b"
          className="mk c"
          style={{ left: 14, bottom: 4, height: 15 }}
        />
      )}
    </>
  );
}

export function Frame({
  view,
  kind,
  marks = true,
  className,
  style,
  zoom,
  side,
  children,
}: Readonly<{
  view: CyberpunkView;
  kind: string;
  zoom?: string;
  side?: string;
  marks?: boolean;
  className?: string;
  style?: CSSProperties;
  children: ReactNode;
}>) {
  const vars = Object.fromEntries(
    FRAME_ART.map((name) => [
      `--cp-${name}`,
      cssUrl(view, `ui/${name.replaceAll("-", "_")}`),
    ])
  );
  return (
    <div
      className={cn("cw", kind, className)}
      style={{ ...vars, ...style } as CSSProperties}
      data-z={zoom}
      data-side={side}
    >
      {marks && <Marks view={view} />}
      {children}
    </div>
  );
}

export function Title({
  children,
  size = 16,
}: Readonly<{ children: ReactNode; size?: number }>) {
  return (
    <span className="hd" style={{ fontSize: size }}>
      {children}
    </span>
  );
}
