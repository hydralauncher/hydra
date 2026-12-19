import { allowedOptions } from "../layout/layout-rules";
import { useTranslation } from "react-i18next";
import { XIcon } from "@primer/octicons-react";
import { useUserDetails } from "@renderer/hooks";
import {
  achMax,
  achKey,
  formatAchPercent,
  achSlots,
  readAchSettings,
  type AchLook,
  type AchRef,
} from "../widgets/ach-settings-model";
import { useShowcaseAchievements } from "../widgets/use-showcase-achievements";
import { AchPicker } from "./ach-picker";
import { Segmented, SettingField } from "./setting-controls";
import { SortableList } from "./sortable-list";
import type { WidgetSettingsProps } from "./settings-props";
import "./game-picker.scss";
import "./ach-settings.scss";

export function AchSettings({
  settings,
  size,
  onChange,
  say,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const { hasActiveSubscription } = useUserDetails();
  const config = readAchSettings(settings);
  const picked = config.achievements;
  const items = useShowcaseAchievements(picked) ?? [];
  const itemByKey = new Map(items.map((item) => [item.key, item]));
  const slots = achSlots(size);

  const setPicked = (next: AchRef[]) => onChange({ achievements: next });

  const toggle = (ref: AchRef) => {
    const key = achKey(ref);
    if (picked.some((item) => achKey(item) === key)) {
      setPicked(picked.filter((item) => achKey(item) !== key));
    } else if (picked.length >= achMax()) {
      say(t("widget_ach_full", { max: achMax() }));
    } else {
      setPicked([...picked, ref]);
    }
  };

  const setLook = (look: AchLook) => {
    if (look === "shot" && !hasActiveSubscription) {
      say(t("widget_ach_souvenirs_cloud"));
      return;
    }
    onChange({ look });
  };

  return (
    <>
      <SettingField label={t("widget_setting_look")}>
        <Segmented
          label={t("widget_setting_look")}
          value={config.look}
          onChange={setLook}
          options={allowedOptions<{
            value: AchLook;
            label: string;
            tag?: string;
          }>("ach", "look", [
            { value: "list", label: t("widget_ach_look_list") },
            {
              value: "shot",
              label: t("widget_ach_look_shot"),
              tag: t("widget_cloud_tag"),
            },
          ])}
        />
        <p className="widget-settings__hint">
          {t(`widget_ach_look_${config.look}_hint`)}
        </p>
      </SettingField>

      <SettingField
        label={t("widget_ach_showcase")}
        count={t("widget_ach_count", { count: picked.length, max: achMax() })}
        hint={
          slots >= achMax()
            ? t("widget_ach_fit_all", { max: achMax() })
            : t("widget_ach_fit_some", {
                count: slots,
                max: achMax(),
                size: `${size.w}×${size.h}`,
              })
        }
      >
        {picked.length === 0 ? (
          <p className="widget-settings__hint">{t("widget_ach_pick_hint")}</p>
        ) : (
          <div className="ach-showcase">
            <SortableList
              items={picked}
              getKey={achKey}
              onReorder={setPicked}
              isOff={(index) => index >= slots}
            >
              {(ref, index) => {
                const item = itemByKey.get(achKey(ref));
                return (
                  <>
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
                  </>
                );
              }}
            </SortableList>
          </div>
        )}
      </SettingField>

      <SettingField label={t("widget_ach_yours")}>
        <AchPicker picked={picked} onToggle={toggle} />
      </SettingField>
    </>
  );
}
