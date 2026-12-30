import cn from "classnames";
import type { CSSProperties, KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import { SearchIcon } from "@primer/octicons-react";
import { MoveIcon } from "lucide-react";
import {
  ZOOM_MAX,
  ZOOM_MIN,
  ZOOM_STEP,
  dragImage,
  nudgeImage,
} from "./image-adjust";
import { useProfileDraft, type MediaKind } from "./profile-draft";
import "./image-adjust-control.scss";

const NUDGE = 10;
const FAST_NUDGE = 40;
const ARROWS: Record<string, [number, number]> = {
  ArrowLeft: [-1, 0],
  ArrowRight: [1, 0],
  ArrowUp: [0, -1],
  ArrowDown: [0, 1],
};

export function ImageAdjustControl({ kind }: Readonly<{ kind: MediaKind }>) {
  const { t } = useTranslation("user_profile");
  const { adjustable, adjust, isSaving } = useProfileDraft();
  const image = adjustable[kind];
  if (!image) return null;

  const handleKeyDown = (event: KeyboardEvent) => {
    const arrow = ARROWS[event.key];
    if (!arrow) return;
    event.preventDefault();
    const by = event.shiftKey ? FAST_NUDGE : NUDGE;
    adjust(kind, nudgeImage(kind, image, arrow[0] * by, arrow[1] * by));
  };

  const isOnPhoto = kind === "avatar";
  const filled = ((image.adjust.z - ZOOM_MIN) / (ZOOM_MAX - ZOOM_MIN)) * 100;

  return (
    <div className={cn("image-adjust", { "image-adjust--photo": isOnPhoto })}>
      <button
        type="button"
        className="image-adjust__move"
        aria-label={t("widget_shots_crop_drag")}
        disabled={isSaving}
        onKeyDown={handleKeyDown}
        onPointerDown={(event) => {
          if (event.button !== 0) return;
          dragImage(kind, image, event, (next) => adjust(kind, next));
        }}
      >
        <MoveIcon size={isOnPhoto ? 16 : 14} />
        {!isOnPhoto && <span>{t("edit_profile_drag")}</span>}
      </button>
      <label className="image-adjust__zoom" title={t("zoom")}>
        <SearchIcon size={14} />
        <input
          type="range"
          min={ZOOM_MIN}
          max={ZOOM_MAX}
          step={ZOOM_STEP}
          value={image.adjust.z}
          aria-label={t("zoom")}
          disabled={isSaving}
          style={{ "--filled": `${filled}%` } as CSSProperties}
          onChange={(event) =>
            adjust(kind, { ...image.adjust, z: Number(event.target.value) })
          }
        />
      </label>
    </div>
  );
}
