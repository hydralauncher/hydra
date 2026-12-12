import { useCallback, useContext, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useLocation, useNavigate } from "react-router";
import { CheckboxField } from "@renderer/components";
import { settingsContext } from "@renderer/context";
import { useAppSelector } from "@renderer/hooks";
import {
  HIDE_COMMUNITY_SCREENSHOTS_SETTING_ID,
  resolveScreenshotPreferences,
} from "@shared";
import type { UserPreferences } from "@types";
import "./settings-context-screenshots.scss";

/**
 * Capture, hotkeys, gamepad combos, upload defaults and the screenshots
 * folder belong to the desktop app. The browser only views screenshots.
 */
export function SettingsContextScreenshots() {
  const { t } = useTranslation("settings");
  const { updateUserPreferences } = useContext(settingsContext);
  const { hash, search } = useLocation();
  const navigate = useNavigate();

  const userPreferences = useAppSelector(
    (state) => state.userPreferences.value
  );

  const [form, setForm] = useState(() =>
    resolveScreenshotPreferences(userPreferences)
  );

  useEffect(() => {
    if (!userPreferences) return;
    setForm(resolveScreenshotPreferences(userPreferences));
  }, [userPreferences]);

  useEffect(() => {
    if (hash !== `#${HIDE_COMMUNITY_SCREENSHOTS_SETTING_ID}`) return;

    const frameId = window.requestAnimationFrame(() => {
      const toggle = document.getElementById(
        HIDE_COMMUNITY_SCREENSHOTS_SETTING_ID
      );
      toggle?.scrollIntoView({ block: "center" });
      toggle?.focus({ focusVisible: true } as FocusOptions);
      navigate({ search }, { replace: true });
    });

    return () => window.cancelAnimationFrame(frameId);
  }, [hash, navigate, search]);

  const savePreferences = useCallback(
    (
      formValues: Partial<typeof form>,
      preferenceValues: Partial<UserPreferences>
    ) => {
      setForm((previous) => ({ ...previous, ...formValues }));
      void updateUserPreferences(preferenceValues);
    },
    [updateUserPreferences]
  );

  return (
    <div className="settings-context-panel settings-screenshots">
      <div className="settings-context-panel__group">
        <h3>{t("screenshots_community_group")}</h3>

        <CheckboxField
          id={HIDE_COMMUNITY_SCREENSHOTS_SETTING_ID}
          label={t("screenshots_hide_community")}
          checked={form.hideCommunity}
          onChange={() =>
            savePreferences(
              { hideCommunity: !form.hideCommunity },
              { hideCommunityScreenshots: !form.hideCommunity }
            )
          }
        />
      </div>
    </div>
  );
}
