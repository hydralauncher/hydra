import { useTranslation } from "react-i18next";
import { Segmented, SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";

export function LevelSettings({
  settings,
  onChange,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const style = settings.style === "gradient" ? "gradient" : "plain";

  return (
    <SettingField label={t("widget_setting_style")}>
      <Segmented
        label={t("widget_setting_style")}
        value={style}
        onChange={(value) => onChange({ style: value })}
        options={[
          { value: "plain", label: t("widget_style_plain") },
          { value: "gradient", label: t("widget_style_gradient") },
        ]}
      />
    </SettingField>
  );
}
