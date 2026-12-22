import { useTranslation } from "react-i18next";
import { useWidgetSeed } from "../widgets/overview-seed";
import { readSlotSection } from "../widgets/slot-game/slot-section";
import { readSlotSetting } from "../widgets/slot-game/slot-settings";
import { isUsableHadesSlot } from "../widgets/hades/hades-data";
import {
  HADES_SLOTS,
  defaultHadesSlot,
  useHadesSlots,
} from "../widgets/hades/use-hades";
import { Segmented, SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";

export function HadesSettings({
  widgetId,
  type,
  settings,
  onChange,
  say,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const info = useHadesSlots();
  const slots = info?.slots ?? null;
  const rendered = readSlotSection(useWidgetSeed(widgetId, settings, type));
  const value =
    readSlotSetting(settings) ??
    rendered?.slot ??
    defaultHadesSlot(slots, info?.active ?? null);
  const slotOf = (slot: number) =>
    slots?.find((item) => item.slot === slot) ?? null;
  const current = slotOf(value);

  const blockedText = (slot: number) => {
    if (!slots) return null;
    const found = slotOf(slot);
    if (found && isUsableHadesSlot(found)) return null;
    return t("widget_hades_save_no_stats", { slot });
  };

  return (
    <SettingField
      label={t("widget_setting_save")}
      hint={t("widget_hades_save_hint")}
    >
      <Segmented
        label={t("widget_setting_save")}
        value={String(value)}
        onChange={(next) => onChange({ slot: Number(next) })}
        options={HADES_SLOTS.map((slot) => {
          const blocked = blockedText(slot);
          return {
            value: String(slot),
            label: t("widget_hades_save_option", { slot }),
            isDisabled: blocked !== null,
            title: blocked ?? undefined,
            onBlocked: blocked ? () => say(blocked) : undefined,
          };
        })}
      />
      {current && isUsableHadesSlot(current) && (
        <p className="widget-settings__hint">
          {t("widget_hades_save_summary", {
            attempts: current.attempts,
            escapes: current.escapes,
          })}
        </p>
      )}
    </SettingField>
  );
}
