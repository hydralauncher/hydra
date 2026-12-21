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

export function Stat({
  label,
  value,
  tone,
  hero,
  className,
}: Readonly<{
  label: string;
  value: ReactNode;
  tone?: string;
  hero?: boolean;
  className?: string;
}>) {
  return (
    <div
      className={cn(
        hero ? "bal-box" : "bal-box2",
        "bal-stat",
        { "bal-stat--hero": hero },
        className
      )}
    >
      <div className="bal-lbl">{label}</div>
      <div className={cn("bal-big", tone)}>{value}</div>
    </div>
  );
}
