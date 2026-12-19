import { allowedOptions } from "../layout/layout-rules";
import { useTranslation } from "react-i18next";
import {
  readGenresLook,
  readGenresShow,
} from "../widgets/genres-settings-model";
import { Segmented, SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";
import "./genres-settings.scss";

export function GenresSettings({
  settings,
  onChange,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");

  return (
    <>
      <SettingField label={t("widget_setting_look")}>
        <Segmented
          label={t("widget_setting_look")}
          value={readGenresLook(settings)}
          onChange={(look) => onChange({ look })}
          options={allowedOptions("genres", "look", [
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
          ])}
        />
      </SettingField>

      <SettingField
        label={t("widget_genres_show")}
        hint={t("widget_genres_show_hint")}
      >
        <Segmented
          label={t("widget_genres_show")}
          value={readGenresShow(settings)}
          onChange={(show) => onChange({ show })}
          options={allowedOptions("genres", "show", [
            { value: "playtime", label: t("widget_genres_show_playtime") },
            { value: "games", label: t("widget_genres_show_games") },
          ])}
        />
      </SettingField>
    </>
  );
}
