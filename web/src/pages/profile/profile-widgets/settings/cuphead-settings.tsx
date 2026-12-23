import { useTranslation } from "react-i18next";
import { enumValues } from "../layout/layout-rules";
import {
  isUsableCupheadSlot,
  readAchView,
} from "../widgets/cuphead/cuphead-data";
import {
  CUPHEAD_SLOTS,
  defaultCupheadSlot,
  readCupheadSlot,
  useCupheadSettingsSection,
  useCupheadSlots,
} from "../widgets/cuphead/use-cuphead";
import { CupheadBossPicker } from "./cuphead-boss-picker";
import { Segmented, SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";

const BOSS_MAX_ROWS = 3;
const ACH_VIEWS = ["medals", "newest"] as const;

export function CupheadAchSettings({
  settings,
  onChange,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  return (
    <SettingField label={t("widget_cup_ach_view")}>
      <Segmented
        label={t("widget_cup_ach_view")}
        value={readAchView(settings)}
        onChange={(view) => onChange({ view })}
        options={ACH_VIEWS.map((value) => ({
          value,
          label: t(`widget_cup_ach_view_${value}`),
        }))}
      />
    </SettingField>
  );
}

const letterOf = (slot: number) => String.fromCodePoint(64 + slot);

export function CupheadSettings({
  widgetId,
  type,
  settings,
  size,
  onChange,
  say,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const info = useCupheadSlots();
  const slots = info?.slots ?? null;
  const rendered = useCupheadSettingsSection(widgetId, settings, type);
  const value =
    readCupheadSlot(settings) ??
    rendered?.slot ??
    defaultCupheadSlot(slots, info?.active ?? null);
  const slotOf = (slot: number) =>
    slots?.find((item) => item.slot === slot) ?? null;
  const current = slotOf(value);
  const bosses = enumValues(type, "boss");
  const showsBoss = bosses.length > 0 && size.h <= BOSS_MAX_ROWS;

  const blockedText = (slot: number) => {
    const found = slotOf(slot);
    if (!found || isUsableCupheadSlot(found)) return null;
    return t("widget_cup_save_no_stats", { slot: letterOf(slot) });
  };

  return (
    <>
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
      {showsBoss && (
        <CupheadBossPicker
          type={type}
          section={rendered}
          bosses={bosses}
          settings={settings}
          onChange={onChange}
          say={say}
        />
      )}
    </>
  );
}
