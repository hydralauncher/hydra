import type { CSSProperties, ReactNode } from "react";
import cn from "classnames";
import { Hx2Img } from "./hades2-media";
import { Hx2Tip, type Hades2View } from "./hades2-widget";

interface BoonTileProps {
  view: Hades2View;
  id: string;
  size: number;
  rarity: string;
  name: string;
  sub?: string;
  body?: string | null;
  color?: string;
  className?: string;
}

export function BoonTile({
  view,
  id,
  size,
  rarity,
  name,
  sub,
  body,
  color,
  className,
}: Readonly<BoonTileProps>) {
  return (
    <Hx2Tip
      className={cn("bn a", className)}
      style={{ width: size, height: size }}
      name={name}
      sub={sub}
      body={body}
      color={color}
    >
      <Hx2Img className="ic" src={view.trait(id)} />
      <Hx2Img className="fr" src={view.icon(`frame_${rarity.toLowerCase()}`)} />
    </Hx2Tip>
  );
}

interface StatBarProps {
  view: Hades2View;
  label: string;
  value: ReactNode;
  width: number;
  icon?: string;
}

export function StatBar({
  view,
  label,
  value,
  width,
  icon,
}: Readonly<StatBarProps>) {
  return (
    <div className="bar a" style={{ width }}>
      <Hx2Img className="c" src={view.src("ui/bar_l.webp")} />
      <Hx2Img className="r" src={view.src("ui/bar_r.webp")} />
      {icon ? (
        <Hx2Img className="bi" src={view.src(`ui/ic_${icon}.webp`)} />
      ) : null}
      <span className="bl">{label}</span>
      <b className="num">{value}</b>
    </div>
  );
}

interface RibbonProps {
  view: Hades2View;
  className: string;
  style?: CSSProperties;
  children: ReactNode;
}

export function BannerLabel({
  view,
  className,
  style,
  children,
}: Readonly<RibbonProps>) {
  return (
    <span className={className} style={style}>
      <Hx2Img src={view.src("ui/banner.webp")} />
      <span>{children}</span>
    </span>
  );
}

export const fitGrid = (
  count: number,
  width: number,
  height: number,
  gap: number
) => {
  const MIN = 26;
  const MAX = 64;
  let best = MIN;
  for (let size = MIN; size <= MAX; size++) {
    const columns = Math.floor((width + gap) / (size + gap));
    if (columns && Math.ceil(count / columns) * (size + gap) - gap <= height) {
      best = size;
    }
  }
  return best;
};

export const cssPx = (value: number) => `${Number(value.toFixed(1))}px`;
