import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { ShotTile } from "./shot-tile";
import { mosaic } from "./shot-mosaic";
import { useUserScreenshots } from "./use-user-screenshots";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";

export const MAX_SHOTS = 8;

const CELL_WIDTH = 300;
const CELL_HEIGHT = 168;
const CELL_GAP = 16;

export const readScreenshotIds = (settings: Record<string, unknown>) =>
  Array.isArray(settings.screenshotIds)
    ? settings.screenshotIds
        .filter((id): id is string => typeof id === "string")
        .slice(0, MAX_SHOTS)
    : [];

export function ShotsWidget({
  settings,
  size,
  isEditing,
}: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const ids = readScreenshotIds(settings);
  const { items, isLoading } = useUserScreenshots(ids);

  const shots = useMemo(() => {
    const chosen =
      ids.length > 0
        ? ids.flatMap((id) => items.filter((item) => item.id === id))
        : items;
    return chosen.slice(0, MAX_SHOTS);
  }, [ids, items]);

  if (shots.length === 0) {
    return (
      <WidgetEmpty
        flush
        label={t("widget_shots_name")}
        text={isLoading ? t("widget_loading") : t("widget_shots_empty")}
      />
    );
  }

  const width = size.w * CELL_WIDTH + (size.w - 1) * CELL_GAP;
  const height = size.h * CELL_HEIGHT + (size.h - 1) * CELL_GAP;
  const tiles = mosaic(shots.length, width >= height);

  return (
    <div className="shots">
      {shots.map((shot, index) => (
        <ShotTile
          key={shot.id}
          shot={shot}
          isEditing={isEditing}
          style={{
            left: `${tiles[index].x}%`,
            top: `${tiles[index].y}%`,
            width: `${tiles[index].w}%`,
            height: `${tiles[index].h}%`,
          }}
        />
      ))}
    </div>
  );
}
