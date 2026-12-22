const VIDEO_PATTERN = /\.(webm|mp4)(\?|$)/i;

interface ArtMediaProps {
  src: string;
  className?: string;
}

export function ArtMedia({ src, className }: Readonly<ArtMediaProps>) {
  if (VIDEO_PATTERN.test(src)) {
    return (
      <video
        className={className}
        src={src}
        autoPlay
        loop
        muted
        playsInline
        draggable={false}
      />
    );
  }

  return (
    <img
      className={className}
      src={src}
      alt=""
      loading="lazy"
      draggable={false}
    />
  );
}
