import { useContext, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { CheckboxField } from "@renderer/components";
import { settingsContext } from "@renderer/context";
import { useAppSelector, useFeature } from "@renderer/hooks";
import type { UserPreferences } from "@types";

import "./settings-context-content-gameplay.scss";
import "./settings-general.scss";

// Not shown on the web: the ready/size badges (the browser has no installed
// games or install sizes).

const buildForm = (preferences: UserPreferences | null) => ({
  autoplayGameTrailers: preferences?.autoplayGameTrailers ?? true,
  disableNsfwAlert: preferences?.disableNsfwAlert ?? false,
  showSensitiveScreenshots: preferences?.showSensitiveScreenshots ?? false,
  showHiddenAchievementsDescription:
    preferences?.showHiddenAchievementsDescription ?? false,
  showInstantGamingPrices: preferences?.showInstantGamingPrices ?? true,
  hideClassicsBookmark: preferences?.hideClassicsBookmark ?? false,
  classicsUseHeroLayout: preferences?.classicsUseHeroLayout ?? false,
  hideLibraryGameBadges: preferences?.hideLibraryGameBadges ?? false,
  hideLibraryClassicsBadges: preferences?.hideLibraryClassicsBadges ?? false,
  hideSteamLibraryBadges: preferences?.hideSteamLibraryBadges ?? false,
  hideEpicLibraryBadges: preferences?.hideEpicLibraryBadges ?? false,
  hideLibraryAchievementProgress:
    preferences?.hideLibraryAchievementProgress ?? false,
  autoplayAnimatedArtwork: preferences?.autoplayAnimatedArtwork ?? false,
  persistFiltersAndSorting: preferences?.persistFiltersAndSorting ?? false,
});

export function SettingsContextContentGameplay() {
  const { t } = useTranslation("settings");
  const { updateUserPreferences } = useContext(settingsContext);
  const { isFeatureEnabled, Feature } = useFeature();
  const isScreenshotsEnabled = isFeatureEnabled(Feature.Screenshots);
  const isInstantGamingEnabled = isFeatureEnabled(Feature.InstantGaming);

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

  return (
    <div className="settings-context-panel">
      <div className="settings-context-panel__group">
        <h3>{t("content_preferences")}</h3>

        <CheckboxField
          label={t("autoplay_trailers_on_game_page")}
          checked={form.autoplayGameTrailers}
          onChange={() =>
            handleChange({
              autoplayGameTrailers: !form.autoplayGameTrailers,
            })
          }
        />

        <CheckboxField
          label={t("disable_nsfw_alert")}
          checked={form.disableNsfwAlert}
          onChange={() =>
            handleChange({ disableNsfwAlert: !form.disableNsfwAlert })
          }
        />

        {isScreenshotsEnabled && (
          <CheckboxField
            label={t("screenshots_show_sensitive")}
            checked={form.showSensitiveScreenshots}
            onChange={() =>
              handleChange({
                showSensitiveScreenshots: !form.showSensitiveScreenshots,
              })
            }
          />
        )}

        <CheckboxField
          label={t("show_hidden_achievement_description")}
          checked={form.showHiddenAchievementsDescription}
          onChange={() =>
            handleChange({
              showHiddenAchievementsDescription:
                !form.showHiddenAchievementsDescription,
            })
          }
        />

        <CheckboxField
          label={t("persist_filters_and_sorting")}
          checked={form.persistFiltersAndSorting}
          onChange={() =>
            handleChange({
              persistFiltersAndSorting: !form.persistFiltersAndSorting,
            })
          }
        />

        {isInstantGamingEnabled && (
          <CheckboxField
            label={
              <span className="settings-general__hinted-label">
                {t("show_instant_gaming_prices")}
                <small>{t("show_instant_gaming_prices_hint")}</small>
              </span>
            }
            checked={form.showInstantGamingPrices}
            onChange={() =>
              handleChange({
                showInstantGamingPrices: !form.showInstantGamingPrices,
              })
            }
          />
        )}
      </div>

      <div className="settings-context-panel__group">
        <h3>{t("library_appearance")}</h3>

        <CheckboxField
          label={t("hide_library_game_badges")}
          checked={form.hideLibraryGameBadges}
          onChange={() =>
            handleChange({
              hideLibraryGameBadges: !form.hideLibraryGameBadges,
            })
          }
        />

        <CheckboxField
          label={t("hide_library_classics_badges")}
          checked={form.hideLibraryClassicsBadges}
          onChange={() =>
            handleChange({
              hideLibraryClassicsBadges: !form.hideLibraryClassicsBadges,
            })
          }
        />

        <CheckboxField
          label={t("hide_library_steam_badges")}
          checked={form.hideSteamLibraryBadges}
          onChange={() =>
            handleChange({
              hideSteamLibraryBadges: !form.hideSteamLibraryBadges,
            })
          }
        />

        <CheckboxField
          label={t("hide_library_epic_badges")}
          checked={form.hideEpicLibraryBadges}
          onChange={() =>
            handleChange({ hideEpicLibraryBadges: !form.hideEpicLibraryBadges })
          }
        />

        <CheckboxField
          label={t("hide_library_achievement_progress")}
          checked={form.hideLibraryAchievementProgress}
          onChange={() =>
            handleChange({
              hideLibraryAchievementProgress:
                !form.hideLibraryAchievementProgress,
            })
          }
        />

        <CheckboxField
          label={t("autoplay_animated_artwork")}
          checked={form.autoplayAnimatedArtwork}
          onChange={() =>
            handleChange({
              autoplayAnimatedArtwork: !form.autoplayAnimatedArtwork,
            })
          }
        />
      </div>

      <div className="settings-context-panel__group">
        <h3>{t("classics_appearance")}</h3>

        <CheckboxField
          label={t("hide_classics_bookmark")}
          checked={form.hideClassicsBookmark}
          onChange={() =>
            handleChange({
              hideClassicsBookmark: !form.hideClassicsBookmark,
            })
          }
        />

        <CheckboxField
          label={t("classics_use_hero_layout")}
          checked={form.classicsUseHeroLayout}
          onChange={() =>
            handleChange({
              classicsUseHeroLayout: !form.classicsUseHeroLayout,
            })
          }
        />
      </div>
    </div>
  );
}
