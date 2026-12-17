import { useTranslation } from "react-i18next";
import cn from "classnames";
import { useSensitiveScreenshot } from "@renderer/components/screenshots";
import type { ProfileScreenshot } from "@types";

interface ShotTileProps {
  shot: ProfileScreenshot;
  isEditing: boolean;
}

export function ShotTile({ shot, isEditing }: Readonly<ShotTileProps>) {
  const { t } = useTranslation("user_profile");
  const { isHidden, reveal } = useSensitiveScreenshot(shot);
  const isCovered = isHidden && !isEditing;

  return (
    <button
      type="button"
      className={cn("shots-widget__tile", {
        "shots-widget__tile--hidden": isCovered,
      })}
      disabled={!isCovered}
      aria-label={isCovered ? t("widget_shots_reveal") : undefined}
      onClick={reveal}
    >
      <img
        src={shot.thumbnailUrl ?? undefined}
        alt={shot.gameTitle ?? ""}
        loading="lazy"
        draggable={false}
      />
      {isCovered && (
        <span className="shots-widget__reveal">{t("widget_shots_reveal")}</span>
      )}
    </button>
  );
}
