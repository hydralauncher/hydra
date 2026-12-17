import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { DeviceCameraIcon } from "@primer/octicons-react";
import { useUserScreenshots } from "./use-user-screenshots";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";

export const MAX_SHOTS = 12;

export const readScreenshotIds = (settings: Record<string, unknown>) =>
  Array.isArray(settings.screenshotIds)
    ? settings.screenshotIds
        .filter((id): id is string => typeof id === "string")
        .slice(0, MAX_SHOTS)
    : [];

export function ShotsWidget({ settings, size }: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const { items, isLoading } = useUserScreenshots();
  const ids = readScreenshotIds(settings);
  const capacity = size.w * size.h;

  const shots = useMemo(() => {
    const chosen =
      ids.length > 0
        ? ids.flatMap((id) => items.filter((item) => item.id === id))
        : items;
    return chosen.slice(0, capacity);
  }, [ids, items, capacity]);

  if (shots.length === 0) {
    return (
      <WidgetEmpty
        icon={<DeviceCameraIcon size={20} />}
        text={isLoading ? t("widget_loading") : t("widget_shots_empty")}
      />
    );
  }

  return (
    <div
      className="shots-widget"
      style={{
        gridTemplateColumns: `repeat(${size.w}, minmax(0, 1fr))`,
        gridTemplateRows: `repeat(${size.h}, minmax(0, 1fr))`,
      }}
    >
      {shots.map((shot) => (
        <img
          key={shot.id}
          className={`shots-widget__image${shot.isSpoiler || shot.isSensitive ? " shots-widget__image--hidden" : ""}`}
          src={shot.thumbnailUrl ?? undefined}
          alt={shot.gameTitle ?? ""}
          loading="lazy"
          draggable={false}
        />
      ))}
    </div>
  );
}
