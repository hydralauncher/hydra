import type { CSSProperties, ReactNode } from "react";
import cn from "classnames";
import type { GameArt } from "../slot-game/game-art";
import { CupCard } from "./cuphead-sheet";
import { CUPHEAD_GRADE_LABEL } from "./cuphead-tables";
import type { CupheadGrade } from "./cuphead-types";

interface SpriteProps {
  art: GameArt;
  id: string;
  className?: string;
  style?: CSSProperties;
  frame?: number;
  animate?: boolean;
}

export function CupSprite({
  art,
  id,
  className,
  style,
  frame,
  animate = true,
}: Readonly<SpriteProps>) {
  const item = art.item(id);
  const src = art.src(id);
  if (!item || !src) return null;
  const frames = item.frames ?? 1;
  const fps = item.fps ?? 12;
  const still = frame !== undefined || !animate || frames <= 1;
  const index = frame ?? 0;
  return (
    <span
      aria-hidden="true"
      className={["cup-sprite", className].filter(Boolean).join(" ")}
      style={{
        aspectRatio: `${item.frameW ?? item.w} / ${item.h}`,
        backgroundImage: `url("${src}")`,
        backgroundSize: `${frames * 100}% 100%`,
        backgroundPosition:
          frames > 1 ? `${(index / (frames - 1)) * 100}% 0` : "0 0",
        ...(still
          ? {}
          : ({
              "--cup-frames": frames,
              animation: `cup-frames ${frames / fps}s steps(${frames - 1}) infinite`,
            } as CSSProperties)),
        ...style,
      }}
    />
  );
}

export function CupImg({
  art,
  id,
  className,
  alt = "",
}: Readonly<{ art: GameArt; id: string; className?: string; alt?: string }>) {
  const src = art.src(id);
  if (!src) return null;
  return <img className={className} src={src} alt={alt} draggable={false} />;
}

export function CupGrade({ grade }: Readonly<{ grade: CupheadGrade | null }>) {
  if (!grade) return <>–</>;
  const label = CUPHEAD_GRADE_LABEL[grade];
  if (!label.endsWith("+")) return <>{label}</>;
  return (
    <>
      {label.slice(0, -1)}
      <span className="cup-pl">+</span>
    </>
  );
}

export function CupMug({
  art,
  id,
  off = false,
  className,
}: Readonly<{ art: GameArt; id: string; off?: boolean; className?: string }>) {
  return (
    <CupImg
      art={art}
      id={`m/${id}`}
      className={cn("cup-mug", className, { "cup-mug--off": off })}
    />
  );
}

interface MiniProps {
  art: GameArt;
  media: ReactNode;
  value: ReactNode;
  total?: ReactNode;
  caption: ReactNode;
  tip: ReactNode;
  tone?: "red" | "gold";
}

export function CupMini({
  art,
  media,
  value,
  total,
  caption,
  tip,
  tone,
}: Readonly<MiniProps>) {
  return (
    <button type="button" className="cup-tw cup-mini">
      <CupCard
        art={art}
        sheet="pause"
        design={[230, 96]}
        className="cup-mini__row"
      >
        <span className="cup-mini__media">{media}</span>
        <span className="cup-mini__text">
          <span
            className={cn(
              "cup-mini__value",
              tone && `cup-mini__value--${tone}`
            )}
          >
            {value}
            {total && <small> / {total}</small>}
          </span>
          <span className="cup-mini__caption">{caption}</span>
        </span>
      </CupCard>
      {tip}
    </button>
  );
}
