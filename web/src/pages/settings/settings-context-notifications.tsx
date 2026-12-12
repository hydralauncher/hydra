import { useContext, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { Button, CheckboxField } from "@renderer/components";
import { settingsContext } from "@renderer/context";
import {
  useAppSelector,
  useGlobalLeaderboardsFeature,
  useUserDetails,
} from "@renderer/hooks";
import { logger } from "@renderer/logger";
import type { UserPreferences } from "@types";

import "./settings-general.scss";

import { requestNotificationPermission } from "@renderer/platform";

const readPermission = () =>
  typeof Notification === "undefined" ? "denied" : Notification.permission;

const buildForm = (preferences: UserPreferences | null) => ({
  friendRequestNotificationsEnabled:
    preferences?.friendRequestNotificationsEnabled ?? false,
  friendStartGameNotificationsEnabled:
    preferences?.friendStartGameNotificationsEnabled ?? true,
  chatMessageNotificationsEnabled:
    preferences?.chatMessageNotificationsEnabled ?? true,
  leaderboardSlamEnabled: preferences?.leaderboardSlamEnabled ?? true,
  leaderboardDropNotificationsEnabled:
    preferences?.leaderboardDropNotificationsEnabled ?? true,
});

export function SettingsContextNotifications() {
  const { t } = useTranslation("settings");
  const { updateUserPreferences } = useContext(settingsContext);

  const userPreferences = useAppSelector(
    (state) => state.userPreferences.value
  );

  const [permission, setPermission] = useState(readPermission);

  const [form, setForm] = useState(() => buildForm(userPreferences));

  const { userDetails, patchUser } = useUserDetails();
  const { isEnabled: isGlobalLeaderboardsEnabled } =
    useGlobalLeaderboardsFeature();
  const savedLeaderboardNotifications =
    userDetails?.allowLeaderboardNotifications ?? true;
  const [leaderboardNotifications, setLeaderboardNotifications] = useState(
    savedLeaderboardNotifications
  );

  useEffect(() => {
    setLeaderboardNotifications(savedLeaderboardNotifications);
  }, [savedLeaderboardNotifications]);

  const toggleLeaderboardNotifications = async () => {
    const next = !leaderboardNotifications;
    setLeaderboardNotifications(next);
    try {
      await patchUser({ allowLeaderboardNotifications: next });
    } catch (error) {
      logger.error("Failed to update leaderboard notifications", error);
      setLeaderboardNotifications(!next);
    }
  };

  const hintedLabel = (label: string, hint: string) => (
    <span className="settings-general__hinted-label">
      {label}
      <small>{hint}</small>
    </span>
  );

  useEffect(() => {
    if (!userPreferences) return;

    setForm((prev) => ({ ...prev, ...buildForm(userPreferences) }));
  }, [userPreferences]);

  const handleChange = async (values: Partial<typeof form>) => {
    setForm((prev) => ({ ...prev, ...values }));
    await updateUserPreferences(values);
  };

  const handleRequestPermission = async () => {
    setPermission(await requestNotificationPermission());
  };

  return (
    <div className="settings-context-panel">
      <div className="settings-context-panel__group">
        <h3>{t("browser_notifications")}</h3>
        <p className="settings-general__hinted-label">
          <small>{t("browser_notifications_hint")}</small>
        </p>
        {permission === "granted" && (
          <p>{t("browser_notifications_allowed")}</p>
        )}
        {permission === "denied" && <p>{t("browser_notifications_blocked")}</p>}
        {permission === "default" && (
          <Button theme="outline" onClick={handleRequestPermission}>
            {t("allow_browser_notifications")}
          </Button>
        )}
      </div>

      <div className="settings-context-panel__group">
        <h3>{t("library_notifications")}</h3>

        <CheckboxField
          label={t("enable_friend_request_notifications")}
          checked={form.friendRequestNotificationsEnabled}
          onChange={() =>
            handleChange({
              friendRequestNotificationsEnabled:
                !form.friendRequestNotificationsEnabled,
            })
          }
        />

        <CheckboxField
          label={t("enable_friend_start_game_notifications")}
          checked={form.friendStartGameNotificationsEnabled}
          onChange={() =>
            handleChange({
              friendStartGameNotificationsEnabled:
                !form.friendStartGameNotificationsEnabled,
            })
          }
        />

        <CheckboxField
          label={t("enable_chat_message_notifications")}
          checked={form.chatMessageNotificationsEnabled}
          onChange={() =>
            handleChange({
              chatMessageNotificationsEnabled:
                !form.chatMessageNotificationsEnabled,
            })
          }
        />
      </div>

      {userDetails && isGlobalLeaderboardsEnabled && (
        <div className="settings-context-panel__group">
          <h3>{t("leaderboard_notifications")}</h3>

          <CheckboxField
            label={hintedLabel(
              t("enable_leaderboard_notifications"),
              t("enable_leaderboard_notifications_hint")
            )}
            checked={leaderboardNotifications}
            onChange={toggleLeaderboardNotifications}
          />

          <CheckboxField
            label={hintedLabel(
              t("enable_leaderboard_slam"),
              t("enable_leaderboard_slam_hint")
            )}
            checked={leaderboardNotifications && form.leaderboardSlamEnabled}
            disabled={!leaderboardNotifications}
            onChange={() =>
              handleChange({
                leaderboardSlamEnabled: !form.leaderboardSlamEnabled,
              })
            }
          />

          <CheckboxField
            label={hintedLabel(
              t("enable_leaderboard_drop_notifications"),
              t("enable_leaderboard_drop_notifications_hint")
            )}
            checked={
              leaderboardNotifications &&
              form.leaderboardDropNotificationsEnabled
            }
            disabled={!leaderboardNotifications}
            onChange={() =>
              handleChange({
                leaderboardDropNotificationsEnabled:
                  !form.leaderboardDropNotificationsEnabled,
              })
            }
          />
        </div>
      )}
    </div>
  );
}
