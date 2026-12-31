import { useTranslation } from "react-i18next";
import { useWidgetSeed } from "../widgets/overview-seed";
import { readSlotSection } from "../widgets/slot-game/slot-section";
import {
  BMW_SLOTS,
  defaultBmwSlot,
  isUsableBmwSlot,
  readBmwSlot,
  useBmwSlots,
} from "../widgets/black-myth-wukong/use-bmw";
import { Segmented, SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";

export function BlackMythSettings({
  widgetId,
  type,
  settings,
  onChange,
  say,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const info = useBmwSlots();
  const slots = info?.slots ?? null;
  const rendered = readSlotSection(useWidgetSeed(widgetId, settings, type));
  const value =
    readBmwSlot(settings) ??
    rendered?.slot ??
    defaultBmwSlot(slots, info?.active ?? null);
  const slotOf = (slot: number) =>
    slots?.find((item) => item.slot === slot) ?? null;
  const current = slotOf(value);

  const blockedText = (slot: number) => {
    if (!slots) return null;
    const found = slotOf(slot);
    if (found && isUsableBmwSlot(found)) return null;
    return t("widget_black_myth_wukong_save_no_stats", { slot });
  };

  return (
    <SettingField
      label={t("widget_setting_save")}
      hint={t("widget_black_myth_wukong_save_hint")}
    >
      <Segmented
        label={t("widget_setting_save")}
        value={String(value)}
        onChange={(next) => onChange({ slot: Number(next) })}
        options={BMW_SLOTS.map((slot) => {
          const blocked = blockedText(slot);
          return {
            value: String(slot),
            label: String(slot),
            isDisabled: blocked !== null,
            title:
              blocked ?? t("widget_black_myth_wukong_save_option", { slot }),
            onBlocked: blocked ? () => say(blocked) : undefined,
          };
        })}
      />
      {current && isUsableBmwSlot(current) && current.level !== null && (
        <p className="widget-settings__hint">
          {t("widget_black_myth_wukong_save_summary", {
            level: current.level,
            hours: Math.floor((current.playtimeSeconds ?? 0) / 3600),
          })}
        </p>
      )}
    </SettingField>
  );
}
