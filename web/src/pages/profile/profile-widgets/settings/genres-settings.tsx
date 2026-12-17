import { useTranslation } from "react-i18next";
import { readGenresLook } from "../widgets/genres-settings-model";
import { Segmented, SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";
import "./genres-settings.scss";

export function GenresSettings({
  settings,
  onChange,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");

  return (
    <SettingField label={t("widget_setting_look")}>
      <Segmented
        label={t("widget_setting_look")}
        value={readGenresLook(settings)}
        onChange={(look) => onChange({ look })}
        options={[
          {
            value: "strip",
            label: t("widget_genres_look_strip"),
            glyph: "setting-glyph--gn-strip",
          },
          {
            value: "radial",
            label: t("widget_genres_look_radial"),
            glyph: "setting-glyph--gn-radial",
          },
          {
            value: "bars",
            label: t("widget_genres_look_bars"),
            glyph: "setting-glyph--gn-bars",
          },
        ]}
      />
    </SettingField>
  );
}
