import { useState } from "react";
import { useTranslation } from "react-i18next";
import { GrabberIcon, XIcon } from "@primer/octicons-react";
import cn from "classnames";
import {
  ACH_MAX,
  achKey,
  formatAchPercent,
  achSlots,
  readAchSettings,
  type AchRef,
} from "../widgets/ach-settings-model";
import { useShowcaseAchievements } from "../widgets/use-showcase-achievements";
import { AchPicker } from "./ach-picker";
import { Segmented, SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";
import "./game-picker.scss";
import "./ach-settings.scss";

export function AchSettings({
  settings,
  size,
  onChange,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const config = readAchSettings(settings);
  const picked = config.achievements;
  const items = useShowcaseAchievements(picked) ?? [];
  const itemByKey = new Map(items.map((item) => [item.key, item]));
  const slots = achSlots(size);
  const [dragKey, setDragKey] = useState<string | null>(null);

  const setPicked = (next: AchRef[]) => onChange({ achievements: next });

  const toggle = (ref: AchRef) => {
    const key = achKey(ref);
    setPicked(
      picked.some((item) => achKey(item) === key)
        ? picked.filter((item) => achKey(item) !== key)
        : [...picked, ref]
    );
  };

  const dropOn = (key: string) => {
    if (!dragKey || dragKey === key) return;
    const keys = picked.map(achKey);
    const next = [...picked];
    const [moved] = next.splice(keys.indexOf(dragKey), 1);
    next.splice(keys.indexOf(key), 0, moved);
    setPicked(next);
  };

  return (
    <>
      <SettingField label={t("widget_setting_look")}>
        <Segmented
          label={t("widget_setting_look")}
          value={config.look}
          onChange={(look) => onChange({ look })}
          options={[
            { value: "list", label: t("widget_ach_look_list") },
            { value: "shot", label: t("widget_ach_look_shot") },
          ]}
        />
        <p className="widget-settings__hint">
          {t(`widget_ach_look_${config.look}_hint`)}
        </p>
      </SettingField>

      <SettingField
        label={t("widget_ach_showcase")}
        count={t("widget_ach_count", { count: picked.length, max: ACH_MAX })}
        hint={
          slots >= ACH_MAX
            ? t("widget_ach_fit_all", { max: ACH_MAX })
            : t("widget_ach_fit_some", {
                count: slots,
                max: ACH_MAX,
                size: `${size.w}×${size.h}`,
              })
        }
      >
        {picked.length === 0 ? (
          <p className="widget-settings__hint">{t("widget_ach_pick_hint")}</p>
        ) : (
          <div className="ach-showcase">
            {picked.map((ref, index) => {
              const key = achKey(ref);
              const item = itemByKey.get(key);
              return (
                <div
                  key={key}
                  draggable
                  title={t("widget_ach_drag")}
                  className={cn("ach-showcase__row", {
                    "ach-showcase__row--off": index >= slots,
                    "ach-showcase__row--drag": dragKey === key,
                  })}
                  onDragStart={() => setDragKey(key)}
                  onDragEnd={() => setDragKey(null)}
                  onDragOver={(event) => event.preventDefault()}
                  onDrop={() => dropOn(key)}
                >
                  <GrabberIcon size={16} className="ach-showcase__grip" />
                  <span className="ach-showcase__number">{index + 1}</span>
                  {item?.iconUrl ? (
                    <img
                      className="ach-showcase__icon"
                      src={item.iconUrl}
                      alt=""
                    />
                  ) : (
                    <span className="ach-showcase__icon" />
                  )}
                  <span className="ach-showcase__text">
                    <b>{item?.displayName ?? ref.name}</b>
                    <span>
                      {[
                        item?.gameTitle,
                        item?.percentage == null
                          ? null
                          : `${formatAchPercent(item.percentage)}%`,
                      ]
                        .filter(Boolean)
                        .join(" · ")}
                    </span>
                    {index >= slots && (
                      <em className="ach-showcase__off">
                        {t("widget_ach_hidden_at_size")}
                      </em>
                    )}
                  </span>
                  <button
                    type="button"
                    className="ach-showcase__remove"
                    aria-label={t("widget_shots_remove")}
                    onClick={() => toggle(ref)}
                  >
                    <XIcon size={14} />
                  </button>
                </div>
              );
            })}
          </div>
        )}
      </SettingField>

      <SettingField label={t("widget_ach_yours")}>
        <AchPicker picked={picked} onToggle={toggle} />
      </SettingField>
    </>
  );
}
