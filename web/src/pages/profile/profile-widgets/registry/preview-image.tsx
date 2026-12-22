import { useState, type ReactNode } from "react";

interface PreviewImageProps {
  src: string;
  className: string;
  fallback?: ReactNode;
}

export function PreviewImage({
  src,
  className,
  fallback = null,
}: Readonly<PreviewImageProps>) {
  const [result, setResult] = useState<{ src: string; ok: boolean } | null>(
    null
  );
  const current = result?.src === src ? result : null;

  return (
    <>
      {!current?.ok && fallback}
      {current?.ok !== false && (
        <img
          className={className}
          src={src}
          alt=""
          loading="lazy"
          decoding="async"
          draggable={false}
          data-loaded={current?.ok ?? false}
          onLoad={() => setResult({ src, ok: true })}
          onError={() => setResult({ src, ok: false })}
        />
      )}
    </>
  );
}
