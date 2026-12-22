import { useTranslation } from "react-i18next";
import { useWidgetSeed } from "../widgets/overview-seed";
import { readSlotSection } from "../widgets/slot-game/slot-section";
import { readSlotSetting } from "../widgets/slot-game/slot-settings";
import { isUsableHollowKnightSlot } from "../widgets/hollow-knight/hollow-knight-data";
import {
  HOLLOW_KNIGHT_SLOTS,
  defaultHollowKnightSlot,
  useHollowKnightSlots,
} from "../widgets/hollow-knight/use-hollow-knight";
import { Segmented, SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";

const SECONDS_PER_HOUR = 3600;
const SECONDS_PER_MINUTE = 60;

export function HollowKnightSettings({
  widgetId,
  type,
  settings,
  onChange,
  say,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const info = useHollowKnightSlots();
  const slots = info?.slots ?? null;
  const rendered = readSlotSection(useWidgetSeed(widgetId, settings, type));
  const value =
    readSlotSetting(settings) ??
    rendered?.slot ??
    defaultHollowKnightSlot(slots, info?.active ?? null);
  const slotOf = (slot: number) =>
    slots?.find((item) => item.slot === slot) ?? null;
  const current = slotOf(value);

  const blockedText = (slot: number) => {
    if (!slots) return null;
    const found = slotOf(slot);
    if (found && isUsableHollowKnightSlot(found)) return null;
    return t("widget_hk_save_no_stats", { slot });
  };

  return (
    <SettingField
      label={t("widget_setting_save")}
      hint={t("widget_hk_save_hint")}
    >
      <Segmented
        label={t("widget_setting_save")}
        value={String(value)}
        onChange={(next) => onChange({ slot: Number(next) })}
        options={HOLLOW_KNIGHT_SLOTS.map((slot) => {
          const blocked = blockedText(slot);
          return {
            value: String(slot),
            label: t("widget_hk_save_option", { slot }),
            isDisabled: blocked !== null,
            title: blocked ?? undefined,
            onBlocked: blocked ? () => say(blocked) : undefined,
          };
        })}
      />
      {current && isUsableHollowKnightSlot(current) && (
        <p className="widget-settings__hint">
          {t("widget_hk_save_summary", {
            percent: Math.round(current.completionPercent),
            hours: Math.floor(current.playTimeSeconds / SECONDS_PER_HOUR),
            minutes: Math.floor(
              (current.playTimeSeconds % SECONDS_PER_HOUR) / SECONDS_PER_MINUTE
            ),
          })}
        </p>
      )}
    </SettingField>
  );
}
