import type { ReactNode } from "react";
import cn from "classnames";
import type { BalatroArt } from "./balatro-assets";
import { RARITIES, stickerId } from "./balatro-constants";
import type { BalatroText } from "./balatro-text";

export function CardImg({
  art,
  id,
  className,
}: Readonly<{ art: BalatroArt; id: string; className?: string }>) {
  return (
    <img
      className={cn("bal-card", className)}
      src={art.src(id)}
      alt=""
      draggable={false}
    />
  );
}

export function StickerImg({
  art,
  stake,
  className,
}: Readonly<{ art: BalatroArt; stake: number; className: string }>) {
  const id = stickerId(stake);
  if (!id || !art.item(id)) return null;
  return (
    <img className={className} src={art.src(id)} alt="" draggable={false} />
  );
}

export function RarityPill({
  text,
  rarity,
}: Readonly<{ text: BalatroText; rarity: number }>) {
  const [label, color] = RARITIES[rarity] ?? RARITIES[1];
  return (
    <span className="bal-pill" style={{ background: color }}>
      {text.label(label)}
    </span>
  );
}

export const formatScore = (
  text: BalatroText,
  value: number,
  naneinf: boolean
) => (naneinf ? "naneinf" : text.num(value));

export type DetailRow = readonly [
  label: string,
  value: ReactNode,
  tone?: string,
];

export function DetailTip({
  title,
  rows,
}: Readonly<{ title: string; rows: readonly DetailRow[] }>) {
  return (
    <span className="bal-tp bal-ktp">
      <b>{title}</b>
      {rows.map(([label, value, tone]) => (
        <span key={label} className="bal-tkv">
          <span>{label}</span>
          <em className={tone}>{value}</em>
        </span>
      ))}
    </span>
  );
}

export function MoreChip({
  label,
  tip,
}: Readonly<{ label: ReactNode; tip: ReactNode }>) {
  return (
    <button type="button" className="bal-more bal-tw">
      {label}
      {tip}
    </button>
  );
}

export function MoreBadge({
  label,
  tip,
}: Readonly<{ label: ReactNode; tip: ReactNode }>) {
  return (
    <button type="button" className="bal-more-badge bal-tw">
      {label}
      {tip}
    </button>
  );
}

export function Stat({
  label,
  value,
  tone,
  hero,
  className,
  tip,
}: Readonly<{
  label: string;
  value: ReactNode;
  tone?: string;
  hero?: boolean;
  className?: string;
  tip?: ReactNode;
}>) {
  const Host = tip ? "button" : "div";
  return (
    <Host
      type={tip ? "button" : undefined}
      className={cn(
        hero ? "bal-box" : "bal-box2",
        "bal-stat",
        { "bal-stat--hero": hero, "bal-tw": tip },
        className
      )}
    >
      <div className="bal-lbl">{label}</div>
      <div className={cn("bal-big", tone)}>{value}</div>
      {tip}
    </Host>
  );
}
