import { allowedOptions } from "../layout/layout-rules";
import { useTranslation } from "react-i18next";
import { readLevelStyle } from "../widgets/level-settings-model";
import { Segmented, SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";

export function LevelSettings({
  settings,
  onChange,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const style = readLevelStyle(settings);

  return (
    <SettingField
      label={t("widget_setting_style")}
      hint={t("widget_level_style_hint")}
    >
      <Segmented
        label={t("widget_setting_style")}
        value={style}
        onChange={(style) => onChange({ style })}
        options={allowedOptions("level", "style", [
          { value: "plain", label: t("widget_level_plain") },
          { value: "color", label: t("widget_level_color") },
          { value: "gradient", label: t("widget_level_gradient") },
        ])}
      />
      <p className="widget-settings__hint">{t(`widget_level_${style}_hint`)}</p>
    </SettingField>
  );
}
