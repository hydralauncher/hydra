import { useTranslation } from "react-i18next";
import { useWidgetSeed } from "../widgets/overview-seed";
import { readSlotSection } from "../widgets/slot-game/slot-section";
import { readSlotSetting } from "../widgets/slot-game/slot-settings";
import { isUsableCupheadSlot } from "../widgets/cuphead/cuphead-data";
import {
  CUPHEAD_SLOTS,
  defaultCupheadSlot,
  useCupheadSlots,
} from "../widgets/cuphead/use-cuphead";
import { Segmented, SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";

const letterOf = (slot: number) => String.fromCodePoint(64 + slot);

export function CupheadSettings({
  widgetId,
  type,
  settings,
  onChange,
  say,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const info = useCupheadSlots();
  const slots = info?.slots ?? null;
  const rendered = readSlotSection(useWidgetSeed(widgetId, settings, type));
  const value =
    readSlotSetting(settings) ??
    rendered?.slot ??
    defaultCupheadSlot(slots, info?.active ?? null);
  const slotOf = (slot: number) =>
    slots?.find((item) => item.slot === slot) ?? null;
  const current = slotOf(value);

  const blockedText = (slot: number) => {
    const found = slotOf(slot);
    if (!found || isUsableCupheadSlot(found)) return null;
    return t("widget_cup_save_no_stats", { slot: letterOf(slot) });
  };

  return (
    <SettingField
      label={t("widget_setting_save")}
      hint={t("widget_cup_save_hint")}
    >
      <Segmented
        label={t("widget_setting_save")}
        value={String(value)}
        onChange={(next) => onChange({ slot: Number(next) })}
        options={CUPHEAD_SLOTS.map((slot) => {
          const blocked = blockedText(slot);
          return {
            value: String(slot),
            label: t("widget_cup_save_option", { slot: letterOf(slot) }),
            isDisabled: blocked !== null,
            title: blocked ?? undefined,
            onBlocked: blocked ? () => say(blocked) : undefined,
          };
        })}
      />
      {current && isUsableCupheadSlot(current) && (
        <p className="widget-settings__hint">
          {t(
            current.dlcPercent > 0
              ? "widget_cup_save_summary_dlc"
              : "widget_cup_save_summary",
            {
              base: Math.round(current.basePercent),
              dlc: Math.round(current.dlcPercent),
              player: current.mugman ? "Mugman" : "Cuphead",
            }
          )}
        </p>
      )}
    </SettingField>
  );
}
