import { useTranslation } from "react-i18next";
import cn from "classnames";
import { CheckIcon } from "@primer/octicons-react";
import { MAX_SHOTS, readScreenshotIds } from "../widgets/shots-widget";
import { useUserScreenshots } from "../widgets/use-user-screenshots";
import { SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";

export function ShotsSettings({
  settings,
  onChange,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const ids = readScreenshotIds(settings);
  const { items, isLoading } = useUserScreenshots(ids);

  const toggle = (id: string) => {
    if (ids.includes(id)) {
      onChange({ screenshotIds: ids.filter((current) => current !== id) });
      return;
    }
    if (ids.length >= MAX_SHOTS) return;
    onChange({ screenshotIds: [...ids, id] });
  };

  return (
    <SettingField
      label={t("widget_setting_screenshots", {
        count: ids.length,
        max: MAX_SHOTS,
      })}
    >
      <p className="setting-field__hint">
        {t("widget_setting_screenshots_hint")}
      </p>
      {items.length === 0 ? (
        <p className="game-picker__empty">
          {isLoading ? t("widget_loading") : t("widget_shots_empty")}
        </p>
      ) : (
        <div className="shot-picker">
          {items.map((item) => {
            const selected = ids.includes(item.id);
            return (
              <button
                key={item.id}
                type="button"
                aria-pressed={selected}
                className={cn("shot-picker__item", {
                  "shot-picker__item--selected": selected,
                })}
                onClick={() => toggle(item.id)}
              >
                <img src={item.thumbnailUrl ?? undefined} alt="" />
                {selected && (
                  <span className="shot-picker__check">
                    <CheckIcon size={12} />
                  </span>
                )}
              </button>
            );
          })}
        </div>
      )}
    </SettingField>
  );
}
