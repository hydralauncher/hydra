import { useTranslation } from "react-i18next";
import { useWidgetSeed } from "../widgets/overview-seed";
import { P3R_STORIES } from "../widgets/persona3/p3r-types";
import {
  defaultP3RStory,
  readP3RStory,
  useP3RStories,
} from "../widgets/persona3/use-p3r";
import { readSlotSection } from "../widgets/slot-game/slot-section";
import { Segmented, SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";

export function P3RSettings({
  widgetId,
  type,
  settings,
  onChange,
  say,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const info = useP3RStories();
  const slots = info?.slots ?? null;
  const rendered = readSlotSection(useWidgetSeed(widgetId, settings, type));
  const value =
    readP3RStory(settings) ??
    rendered?.slot ??
    defaultP3RStory(slots, info?.active ?? null, (story) => story.hasStats);
  const nameOf = (slot: number) => t(`widget_p3r_story_${slot}`);

  const blockedText = (slot: number) => {
    if (!slots) return null;
    if (slots.find((story) => story.slot === slot)?.hasStats) return null;
    return t("widget_p3r_story_no_stats", { story: nameOf(slot) });
  };

  return (
    <SettingField
      label={t("widget_p3r_setting_story")}
      hint={t("widget_p3r_story_hint")}
    >
      <Segmented
        label={t("widget_p3r_setting_story")}
        value={String(value)}
        onChange={(next) => onChange({ slot: Number(next) })}
        options={P3R_STORIES.map((slot) => {
          const blocked = blockedText(slot);
          return {
            value: String(slot),
            label: nameOf(slot),
            isDisabled: blocked !== null,
            title: blocked ?? undefined,
            onBlocked: blocked ? () => say(blocked) : undefined,
          };
        })}
      />
    </SettingField>
  );
}
