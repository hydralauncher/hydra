import { useEffect, useRef, useState } from "react";
import type { AvatarFrame } from "@types";
import "./framed-avatar.scss";

const NEAR_SCREEN = "200px";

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
  const [isNear, setIsNear] = useState(false);

  useEffect(() => {
    const video = videoRef.current;
    if (!video) return undefined;
    const observer = new IntersectionObserver(
      ([entry]) => {
        if (!entry.isIntersecting) {
          video.pause();
          return;
        }
        setIsNear(true);
        video.play().catch(() => undefined);
      },
      { rootMargin: NEAR_SCREEN }
    );
    observer.observe(video);
    return () => observer.disconnect();
  }, []);

  return (
    <video
      ref={videoRef}
      className="framed-avatar__art"
      src={isNear ? src : undefined}
      autoPlay
      muted
      loop
      playsInline
      disablePictureInPicture
      aria-hidden="true"
      tabIndex={-1}
      onError={() => {
        if (isNear) onError();
      }}
    />
  );
}
