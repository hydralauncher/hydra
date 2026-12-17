import { useTranslation } from "react-i18next";
import cn from "classnames";
import {
  useScreenshotSpoiler,
  useSensitiveScreenshot,
} from "@renderer/components/screenshots";
import type { ProfileScreenshot } from "@types";

interface ShotTileProps {
  shot: ProfileScreenshot;
  isEditing: boolean;
}

export function ShotTile({ shot, isEditing }: Readonly<ShotTileProps>) {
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
    />
  );

  if (!isCovered) {
    return <div className="shots-widget__tile">{image}</div>;
  }

  return (
    <button
      type="button"
      className="shots-widget__tile shots-widget__tile--hidden"
      aria-label={label}
      onClick={sensitive.isHidden ? sensitive.reveal : spoiler.reveal}
    >
      {image}
      <span className="shots-widget__reveal">{label}</span>
    </button>
  );
}
