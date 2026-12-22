import { useEffect, useRef, useState, type ReactNode } from "react";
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
) => (naneinf ? "naneinf" : text.score(value));

const SCORE_SCALE_STEP = 0.01;

export function ScoreFit({ children }: Readonly<{ children: ReactNode }>) {
  const ref = useRef<HTMLSpanElement>(null);
  const [scale, setScale] = useState(1);
  const scaleRef = useRef(1);
  useEffect(() => {
    const el = ref.current;
    const box = el?.parentElement;
    if (!el || !box) return;
    const measure = () => {
      const style = getComputedStyle(box);
      const room =
        box.clientWidth -
        Number.parseFloat(style.paddingLeft) -
        Number.parseFloat(style.paddingRight);
      const natural = el.offsetWidth / scaleRef.current;
      const next =
        room > 0 && natural > room
          ? Math.floor(room / natural / SCORE_SCALE_STEP) * SCORE_SCALE_STEP
          : 1;
      if (Math.abs(next - scaleRef.current) < SCORE_SCALE_STEP) return;
      scaleRef.current = next;
      setScale(next);
    };
    measure();
    const mutations = new MutationObserver(measure);
    mutations.observe(el, {
      childList: true,
      characterData: true,
      subtree: true,
    });
    const resize = new ResizeObserver(measure);
    resize.observe(box);
    return () => {
      mutations.disconnect();
      resize.disconnect();
    };
  }, []);
  return (
    <span
      ref={ref}
      className="bal-score"
      style={scale < 1 ? { fontSize: `${scale}em` } : undefined}
    >
      {children}
    </span>
  );
}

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
