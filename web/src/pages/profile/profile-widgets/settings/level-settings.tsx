import { useTranslation } from "react-i18next";
import { RadioList, SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";

export function LevelSettings({
  settings,
  onChange,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const style = settings.style === "gradient" ? "gradient" : "plain";

  return (
    <SettingField
      label={t("widget_setting_style")}
      hint={t("widget_level_style_hint")}
    >
      <RadioList
        label={t("widget_setting_style")}
        value={style}
        onChange={(value) => onChange({ style: value })}
        options={[
          {
            value: "plain",
            label: t("widget_style_plain"),
            sub: t("widget_style_plain_sub"),
          },
          {
            value: "gradient",
            label: t("widget_style_gradient"),
            sub: t("widget_style_gradient_sub"),
          },
        ]}
      />
    </SettingField>
  );
}
