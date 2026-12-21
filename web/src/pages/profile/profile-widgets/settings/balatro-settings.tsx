import { useTranslation } from "react-i18next";
import { useWidgetSeed } from "../widgets/overview-seed";
import { isUsableSlot, readSection } from "../widgets/balatro/balatro-data";
import {
  BALATRO_SLOTS,
  defaultBalatroSlot,
  readBalatroSlot,
} from "../widgets/balatro/balatro-settings-model";
import { useBalatroSlots } from "../widgets/balatro/use-balatro";
import { Segmented, SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";

export function BalatroSettings({
  widgetId,
  type,
  settings,
  onChange,
  say,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const info = useBalatroSlots();
  const slots = info?.slots ?? null;
  const rendered = readSection(useWidgetSeed(widgetId, settings, type));
  const value =
    readBalatroSlot(settings) ??
    rendered?.slot ??
    defaultBalatroSlot(slots, info?.active ?? null);
  const slotOf = (slot: number) =>
    slots?.find((item) => item.slot === slot) ?? null;
  const current = slotOf(value);

  const blockedText = (slot: number) => {
    const info = slotOf(slot);
    if (!info) return null;
    if (info.unlockAll) return t("widget_bal_save_unlock_all", { slot });
    if (!info.hasStats) return t("widget_bal_save_no_stats", { slot });
    return null;
  };

  return (
    <SettingField
      label={t("widget_setting_save")}
      hint={t("widget_bal_save_hint")}
    >
      <Segmented
        label={t("widget_setting_save")}
        value={String(value)}
        onChange={(next) => onChange({ slot: Number(next) })}
        options={BALATRO_SLOTS.map((slot) => {
          const blocked = blockedText(slot);
          return {
            value: String(slot),
            label: t("widget_bal_save_option", { slot }),
            isDisabled: blocked !== null,
            title: blocked ?? undefined,
            onBlocked: blocked ? () => say(blocked) : undefined,
          };
        })}
      />
      {current && isUsableSlot(current) && (
        <p className="widget-settings__hint">
          {t("widget_bal_save_summary", {
            wins: current.wins,
            rounds: current.rounds,
          })}
        </p>
      )}
    </SettingField>
  );
}
