import { createContext, useContext, useEffect, useRef, useState } from "react";
import type { AvatarFrame } from "@types";
import "./framed-avatar.scss";

const NEAR_SCREEN = "200px";

export const FrameMotionContext = createContext(true);

export function FrameArt({ frame }: Readonly<{ frame: AvatarFrame }>) {
  const [hasFailed, setHasFailed] = useState(false);

  if (hasFailed) return null;

  const fail = () => setHasFailed(true);

  return frame.assetType === "VIDEO" ? (
    <FrameVideo src={frame.assetUrl} onError={fail} />
  ) : (
    <img
      className="framed-avatar__art"
      src={frame.assetUrl}
      alt=""
      loading="lazy"
      decoding="async"
      draggable={false}
      onError={fail}
    />
  );
}

function FrameVideo({
  src,
  onError,
}: Readonly<{ src: string; onError: () => void }>) {
  const videoRef = useRef<HTMLVideoElement>(null);
  const canMove = useContext(FrameMotionContext);
  const [isNear, setIsNear] = useState(false);
  const [hasSource, setHasSource] = useState(false);
  const isPlaying = canMove && isNear;

  useEffect(() => {
    const video = videoRef.current;
    if (!video) return undefined;
    const observer = new IntersectionObserver(
      ([entry]) => {
        setIsNear(entry.isIntersecting);
        if (entry.isIntersecting) setHasSource(true);
      },
      { rootMargin: NEAR_SCREEN }
    );
    observer.observe(video);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    const video = videoRef.current;
    if (!video || !hasSource) return;
    if (isPlaying) video.play().catch(() => undefined);
    else video.pause();
  }, [hasSource, isPlaying]);

  return (
    <video
      ref={videoRef}
      className="framed-avatar__art"
      src={hasSource ? src : undefined}
      muted
      loop
      playsInline
      disablePictureInPicture
      aria-hidden="true"
      tabIndex={-1}
      onError={() => {
        if (hasSource) onError();
      }}
    />
  );
}
