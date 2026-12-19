import { allowedOptions } from "../layout/layout-rules";
import { useTranslation } from "react-i18next";
import { readPlaytimeLook } from "../widgets/playtime-settings-model";
import { Segmented, SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";
import "./playtime-settings.scss";

export function PlaytimeSettings({
  settings,
  onChange,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");

  return (
    <SettingField label={t("widget_setting_look")}>
      <Segmented
        label={t("widget_setting_look")}
        value={readPlaytimeLook(settings)}
        onChange={(look) => onChange({ look })}
        options={allowedOptions("playtime", "look", [
          {
            value: "plain",
            label: t("widget_look_number"),
            glyph: "setting-glyph--pt-plain",
          },
          {
            value: "dial",
            label: t("widget_look_dial"),
            glyph: "setting-glyph--pt-dial",
          },
        ])}
      />
    </SettingField>
  );
}
