import { useTranslation } from "react-i18next";
import { AlertIcon } from "@primer/octicons-react";
import { isUsableSlot } from "../widgets/balatro/balatro-data";
import {
  BALATRO_SLOTS,
  defaultBalatroSlot,
  readBalatroSlot,
} from "../widgets/balatro/balatro-settings-model";
import { useBalatroSlots } from "../widgets/balatro/use-balatro";
import { Segmented, SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";
import "./balatro-settings.scss";

export function BalatroSettings({
  settings,
  onChange,
  say,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const slots = useBalatroSlots();
  const value = readBalatroSlot(settings) ?? defaultBalatroSlot(slots) ?? 1;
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

  const warnings = BALATRO_SLOTS.filter((slot) => slotOf(slot)?.unlockAll);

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
      {warnings.map((slot) => (
        <p key={slot} className="balatro-settings__warn" role="note">
          <AlertIcon size={14} />
          <span>{t("widget_bal_save_unlock_all", { slot })}</span>
        </p>
      ))}
    </SettingField>
  );
}
