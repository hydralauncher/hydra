import type { CSSProperties } from "react";
import cn from "classnames";

interface Hx2ImgProps {
  src?: string;
  className?: string;
  style?: CSSProperties;
}

export function Hx2Img({ src, className, style }: Readonly<Hx2ImgProps>) {
  if (!src) return null;
  return <img className={className} src={src} alt="" style={style} />;
}

interface Hx2VideoProps {
  src?: string;
  poster?: string;
  reduced: boolean;
  play?: boolean;
  className?: string;
  style?: CSSProperties;
}

export const LOOP_VIDEO_CLASS = "hx2-loop";

export function Hx2Video({
  src,
  poster,
  reduced,
  play = true,
  className,
  style,
}: Readonly<Hx2VideoProps>) {
  if (reduced && poster) {
    return <img className={className} src={poster} alt="" style={style} />;
  }
  if (!src) return <Hx2Img src={poster} className={className} style={style} />;
  const running = play && !reduced;
  return (
    <video
      className={cn(className, { [LOOP_VIDEO_CLASS]: running })}
      src={src}
      poster={poster}
      style={style}
      muted
      loop
      playsInline
      preload={running ? "auto" : "metadata"}
      autoPlay={running}
    />
  );
}
