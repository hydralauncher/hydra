import type { CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import {
  useScreenshotSpoiler,
  useSensitiveScreenshot,
} from "@renderer/components/screenshots";
import type { ProfileScreenshot } from "@types";

interface ShotTileProps {
  shot: ProfileScreenshot;
  isEditing: boolean;
  style: CSSProperties;
  imageStyle?: CSSProperties;
}

export function ShotTile({
  shot,
  isEditing,
  style,
  imageStyle,
}: Readonly<ShotTileProps>) {
  const { t } = useTranslation("screenshots");
  const sensitive = useSensitiveScreenshot(shot);
  const spoiler = useScreenshotSpoiler(shot);
  const isCovered = (sensitive.isHidden || spoiler.isHidden) && !isEditing;
  const label = sensitive.isHidden
    ? t("sensitive_content")
    : t("spoiler_reveal");

  const image = (
    <img
      src={shot.thumbnailUrl ?? undefined}
      alt={shot.gameTitle ?? ""}
      loading="lazy"
      draggable={false}
      style={imageStyle}
    />
  );

  if (!isCovered) {
    return (
      <span className="shots__tile" style={style}>
        {image}
      </span>
    );
  }

  return (
    <button
      type="button"
      className="shots__tile shots__tile--hidden"
      style={style}
      aria-label={label}
      onClick={sensitive.isHidden ? sensitive.reveal : spoiler.reveal}
    >
      {image}
      <span className="shots__reveal">{label}</span>
    </button>
  );
}
