import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { ShotTile } from "./shot-tile";
import { mosaic } from "./shot-mosaic";
import {
  maxShots,
  cropOf,
  cropStyle,
  readShotsSettings,
  shotBox,
} from "./shots-settings-model";
import { useUserScreenshots } from "./use-user-screenshots";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";
import "./widget-text.scss";
import "./shots-widget.scss";
import "./shot-fx.scss";

export function ShotsWidget({
  widgetId,
  settings,
  size,
  isEditing,
}: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const config = readShotsSettings(settings);
  const { ids } = config;
  const { items, isLoading } = useUserScreenshots(
    ids,
    false,
    widgetId,
    settings
  );

  const shots = useMemo(() => {
    return ids
      .flatMap((id) => items.filter((item) => item.id === id))
      .slice(0, maxShots());
  }, [ids, items]);

  if (shots.length === 0) {
    if (ids.length > 0 && isLoading) return null;
    return (
      <WidgetEmpty
        label={t("widget_shots_name")}
        text={t("widget_shots_empty")}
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
