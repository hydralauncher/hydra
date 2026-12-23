import { useTranslation } from "react-i18next";
import { SelectField } from "@renderer/components";
import { RE4_STAGES } from "../widgets/re4/re4-data";
import { RE4_STAGE_NAMES } from "../widgets/re4/re4-mercenaries-widget";
import {
  readRe4Background,
  readRe4Names,
  readRe4Screen,
  readRe4Slot,
  readRe4Stage,
} from "../widgets/re4/re4-settings-model";
import { useRe4Text } from "../widgets/re4/re4-text";
import { useRe4Saves } from "../widgets/re4/use-re4";
import { allowedOptions, settingRule } from "../layout/layout-rules";
import { CheckRow, Segmented, SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";

const AUTO = "auto";

export function Re4SlotSettings({
  settings,
  onChange,
}: Readonly<WidgetSettingsProps>) {
  const text = useRe4Text();
  const { t } = text;
  const info = useRe4Saves();
  const picked = readRe4Slot(settings);
  const saves = info?.slots ?? [];
  const newest = saves.find(({ slot }) => slot === info?.active);
  const usable = saves.filter(({ kind }) => kind !== "corrupt");
  const options = usable.map((save) => ({
    key: String(save.slot),
    value: String(save.slot),
    label: t("widget_re4_save_option", {
      slot: save.slot,
      name: text.saveName(save),
    }),
  }));
  if (picked !== null && !usable.some(({ slot }) => slot === picked)) {
    options.push({
      key: String(picked),
      value: String(picked),
      label: t("widget_re4_save_option_empty", { slot: picked }),
    });
  }
  const current =
    picked === null ? newest : saves.find(({ slot }) => slot === picked);

  return (
    <SettingField
      label={t("widget_setting_save")}
      hint={t("widget_bal_save_hint")}
    >
      <SelectField
        theme="dark"
        aria-label={t("widget_setting_save")}
        value={picked === null ? AUTO : String(picked)}
        options={[
          { key: AUTO, value: AUTO, label: t("widget_re4_save_newest") },
          ...options,
        ]}
        onChange={({ target }) =>
          onChange({
            slot: target.value === AUTO ? undefined : Number(target.value),
          })
        }
      />
      {current && (
        <p className="widget-settings__hint">{text.saveSummary(current)}</p>
      )}
    </SettingField>
  );
}

export function Re4MercenariesSettings({
  type,
  settings,
  onChange,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const background = readRe4Background(settings);
  const backgrounds = allowedOptions(type, "background", [
    { value: "scene", label: t("widget_re4_background_scene") },
    { value: "stage", label: t("widget_re4_background_stage") },
  ]);
  return (
    <>
      <SettingField label={t("widget_re4_stage")}>
        <SelectField
          theme="dark"
          aria-label={t("widget_re4_stage")}
          value={readRe4Stage(settings) ?? AUTO}
          options={[
            { key: AUTO, value: AUTO, label: t("widget_re4_stage_best") },
            ...allowedOptions(
              type,
              "stage",
              RE4_STAGES.map((stage) => ({
                key: stage,
                value: stage,
                label: RE4_STAGE_NAMES[stage],
              }))
            ),
          ]}
          onChange={({ target }) =>
            onChange({
              stage: target.value === AUTO ? undefined : target.value,
            })
          }
        />
      </SettingField>
      {settingRule(type, "background") && (
        <SettingField label={t("widget_re4_background")}>
          <Segmented
            label={t("widget_re4_background")}
            value={background}
            onChange={(value) => onChange({ background: value })}
            options={backgrounds}
          />
        </SettingField>
      )}
      {background === "scene" && (
        <SettingField>
          <CheckRow
            label={t("widget_re4_names")}
            checked={readRe4Names(settings)}
            onChange={(names) => onChange({ names })}
          />
        </SettingField>
      )}
    </>
  );
}

export function Re4TypewriterSettings({
  type,
  settings,
  onChange,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  return (
    <SettingField label={t("widget_re4_screen")}>
      <Segmented
        label={t("widget_re4_screen")}
        value={readRe4Screen(settings)}
        onChange={(screen) => onChange({ screen })}
        options={allowedOptions(type, "screen", [
          { value: "load", label: t("widget_re4_screen_load") },
          { value: "save", label: t("widget_re4_screen_save") },
        ])}
      />
    </SettingField>
  );
}
