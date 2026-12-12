import { useContext, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { changeLanguage } from "i18next";
import { orderBy } from "lodash-es";

import { CheckboxField, SelectField } from "@renderer/components";
import type { UserPreferences } from "@types";
import { settingsContext } from "@renderer/context";
import { useAppSelector } from "@renderer/hooks";
import { isAnalyticsAvailable } from "@renderer/services/analytics";
import languageResources from "@locales";
import { SettingsAppearance } from "./appearance/settings-appearance";
import "./settings-general.scss";

interface LanguageOption {
  option: string;
  nativeName: string;
}

const LANGUAGE_OPTIONS: LanguageOption[] = orderBy(
  Object.entries(languageResources).map(([language, value]) => ({
    nativeName: value.language_name,
    option: language,
  })),
  ["nativeName"],
  "asc"
);

interface SettingsContextGeneralProps {
  appearance: {
    theme: string | null;
    authorId: string | null;
    authorName: string | null;
  };
}

const resolveLanguage = (language: string | undefined) => {
  const languageKeys = Object.keys(languageResources);

  return (
    languageKeys.find((languageKey) => languageKey === language) ??
    languageKeys.find((languageKey) =>
      languageKey.startsWith(language?.split("-")[0] ?? "en")
    ) ??
    "en"
  );
};

const buildForm = (preferences: UserPreferences | null) => ({
  language: resolveLanguage(preferences?.language),
  launchToLibraryPage: preferences?.launchToLibraryPage ?? false,
  openFriendsWindowOnStartup: preferences?.openFriendsWindowOnStartup ?? false,
  usageAnalytics: preferences?.usageAnalytics ?? true,
});

/**
 * Download folders, startup, tray and window options belong to the desktop
 * app; the browser keeps the language, the start page and the appearance.
 */
export function SettingsContextGeneral({
  appearance,
}: Readonly<SettingsContextGeneralProps>) {
  const { t } = useTranslation("settings");
  const { updateUserPreferences } = useContext(settingsContext);

  const userPreferences = useAppSelector(
    (state) => state.userPreferences.value
  );

  const [form, setForm] = useState(() => buildForm(userPreferences));

  useEffect(() => {
    if (!userPreferences) return;
    setForm(buildForm(userPreferences));
  }, [userPreferences]);

  const handleChange = (values: Partial<typeof form>) => {
    setForm((prev) => ({ ...prev, ...values }));
    updateUserPreferences(values);
  };

  const handleLanguageChange = (
    event: React.ChangeEvent<HTMLSelectElement>
  ) => {
    const value = event.target.value;
    handleChange({ language: value });
    changeLanguage(value);
  };

  return (
    <div className="settings-context-panel">
      <div className="settings-context-panel__group">
        <h3>{t("app_basics")}</h3>

        <SelectField
          label={t("language")}
          value={form.language}
          onChange={handleLanguageChange}
          options={LANGUAGE_OPTIONS.map((language) => ({
            key: language.option,
            value: language.option,
            label: language.nativeName,
          }))}
        />
      </div>

      {/* Web wording for the desktop startup options: the same preferences,
          applied when Hydra opens in a tab. */}
      <div className="settings-context-panel__group">
        <h3>{t("start_page")}</h3>

        <CheckboxField
          label={t("open_on_library_page")}
          checked={form.launchToLibraryPage}
          onChange={() =>
            handleChange({
              launchToLibraryPage: !form.launchToLibraryPage,
            })
          }
        />

        <CheckboxField
          label={t("open_friends_panel_on_open")}
          checked={form.openFriendsWindowOnStartup}
          onChange={() =>
            handleChange({
              openFriendsWindowOnStartup: !form.openFriendsWindowOnStartup,
            })
          }
        />

        {isAnalyticsAvailable && (
          <CheckboxField
            label={
              <span className="settings-general__hinted-label">
                {t("usage_analytics")}
                <small>{t("usage_analytics_description")}</small>
              </span>
            }
            checked={form.usageAnalytics}
            onChange={() =>
              handleChange({ usageAnalytics: !form.usageAnalytics })
            }
          />
        )}
      </div>

      <div className="settings-context-panel__group">
        <h3>{t("appearance")}</h3>
        <SettingsAppearance appearance={appearance} />
      </div>
    </div>
  );
}
