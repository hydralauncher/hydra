import type { CSSProperties } from "react";
import type { GameArt } from "./game-art";

export interface PictureProps {
  view: { art: GameArt };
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

export const delay = (seconds: number): CSSProperties => ({
  animationDelay: `${seconds.toFixed(2)}s`,
});
