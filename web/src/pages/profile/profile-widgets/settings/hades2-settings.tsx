import { useTranslation } from "react-i18next";
import { useWidgetSeed } from "../widgets/overview-seed";
import { readSlotSection } from "../widgets/slot-game/slot-section";
import { readSlotSetting } from "../widgets/slot-game/slot-settings";
import { isUsableHades2Slot } from "../widgets/hades2/hades2-data";
import {
  HADES2_SLOTS,
  defaultHades2Slot,
  useHades2Slots,
} from "../widgets/hades2/use-hades2";
import { Segmented, SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";

export function Hades2Settings({
  widgetId,
  type,
  settings,
  onChange,
  say,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const info = useHades2Slots();
  const slots = info?.slots ?? null;
  const rendered = readSlotSection(useWidgetSeed(widgetId, settings, type));
  const value =
    readSlotSetting(settings) ??
    rendered?.slot ??
    defaultHades2Slot(slots, info?.active ?? null);
  const slotOf = (slot: number) =>
    slots?.find((item) => item.slot === slot) ?? null;
  const current = slotOf(value);

  const blockedText = (slot: number) => {
    if (!slots) return null;
    const found = slotOf(slot);
    if (found && isUsableHades2Slot(found)) return null;
    return t("widget_hades2_save_no_stats", { slot });
  };

  return (
    <SettingField
      label={t("widget_setting_save")}
      hint={t("widget_hades2_save_hint")}
    >
      <Segmented
        label={t("widget_setting_save")}
        value={String(value)}
        onChange={(next) => onChange({ slot: Number(next) })}
        options={HADES2_SLOTS.map((slot) => {
          const blocked = blockedText(slot);
          return {
            value: String(slot),
            label: t("widget_hades2_save_option", { slot }),
            isDisabled: blocked !== null,
            title: blocked ?? undefined,
            onBlocked: blocked ? () => say(blocked) : undefined,
          };
        })}
      />
      {current && isUsableHades2Slot(current) && (
        <p className="widget-settings__hint">
          {t("widget_hades2_save_summary", {
            runs: current.runs,
            clears: current.clears,
          })}
        </p>
      )}
    </SettingField>
  );
}
