import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { ShotTile } from "./shot-tile";
import { mosaic } from "./shot-mosaic";
import {
  MAX_SHOTS,
  cropOf,
  cropStyle,
  readShotsSettings,
} from "./shots-settings-model";
import { useUserScreenshots } from "./use-user-screenshots";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";
import "./shot-fx.scss";

const CELL_WIDTH = 300;
const CELL_HEIGHT = 168;
const CELL_GAP = 16;

export const shotBox = (size: { w: number; h: number }) => ({
  width: size.w * CELL_WIDTH + (size.w - 1) * CELL_GAP,
  height: size.h * CELL_HEIGHT + (size.h - 1) * CELL_GAP,
});

export function ShotsWidget({
  settings,
  size,
  isEditing,
}: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const config = readShotsSettings(settings);
  const { ids } = config;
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

  const { width, height } = shotBox(size);
  const tiles = mosaic(shots.length, width >= height, config.big === "end");

  return (
    <div className="shots">
      {shots.map((shot, index) => (
        <ShotTile
          key={shot.id}
          shot={shot}
          isEditing={isEditing}
          imageStyle={cropStyle(cropOf(config.crops, shot.id))}
          style={{
            left: `${tiles[index].x}%`,
            top: `${tiles[index].y}%`,
            width: `${tiles[index].w}%`,
            height: `${tiles[index].h}%`,
          }}
        />
      ))}
      <div className={`shot-fx shot-fx--${config.fx}`} aria-hidden />
    </div>
  );
}
