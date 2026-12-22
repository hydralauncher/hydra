import type { CSSProperties } from "react";
import type { GameArt } from "../slot-game/game-art";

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
