import { useState } from "react";
import "./capture-game-icon.scss";

interface CaptureGameIconProps {
  title: string;
  iconUrl: string | null;
}

export function CaptureGameIcon({
  title,
  iconUrl,
}: Readonly<CaptureGameIconProps>) {
  const [failedUrl, setFailedUrl] = useState<string | null>(null);

  return (
    <span className="capture-game-icon" aria-hidden="true">
      {iconUrl && iconUrl !== failedUrl ? (
        <img
          src={iconUrl}
          alt=""
          loading="lazy"
          onError={() => setFailedUrl(iconUrl)}
        />
      ) : (
        Array.from(title.trim())[0]?.toUpperCase()
      )}
    </span>
  );
}
