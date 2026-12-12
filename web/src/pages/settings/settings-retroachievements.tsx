import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { Button, CheckboxField, GuideLink, Modal } from "@renderer/components";
import { useAppSelector, useToast, useUserDetails } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import { LinkExternalIcon, PersonIcon, SyncIcon } from "@primer/octicons-react";
import { AuthPage } from "@shared";

import retroAchievementsLogo from "@renderer/assets/icons/retroachievements.png";
import {
  SettingsIntegrationCard,
  SettingsIntegrationLastSynced,
} from "./settings-integration-card";
import {
  RETRO_ACHIEVEMENTS_INTEGRATION_ENDPOINT,
  type RetroAchievementsIntegration,
} from "./retroachievements-integration";

import "./settings-retroachievements.scss";

import { bridge } from "@renderer/platform";
const RETRO_ACHIEVEMENTS_USER_PIC_URL =
  "https://media.retroachievements.org/UserPic";

const STATUS_ICON_SIZE = 14;
const AVATAR_FALLBACK_ICON_SIZE = 28;

export function SettingsRetroAchievements() {
  const { userDetails } = useUserDetails();
  const { showSuccessToast, showErrorToast } = useToast();
  const { t } = useTranslation("settings");

  const [isLoading, setIsLoading] = useState(() => Boolean(userDetails));
  const [isSubmitting, setIsSubmitting] = useState(false);
  const [isRefreshing, setIsRefreshing] = useState(false);
  const [lastCheckedAt, setLastCheckedAt] = useState<string | null>(null);
  const [integration, setIntegration] = useState<RetroAchievementsIntegration>({
    connected: false,
  });
  const [avatarError, setAvatarError] = useState(false);
  const [showDisconnectModal, setShowDisconnectModal] = useState(false);
  const [showDeleteAchievementsModal, setShowDeleteAchievementsModal] =
    useState(false);
  const [deleteAchievementsOnDisconnect, setDeleteAchievementsOnDisconnect] =
    useState(true);

  const hasLocalApiKey = useAppSelector((state) =>
    Boolean(state.userPreferences.value?.retroAchievementsWebApiKey)
  );

  const connectedUsername = integration.connected ? integration.username : null;
  const isInvalid =
    integration.connected &&
    integration.retroAchievementsAccountStatus === "invalid_credentials";
  const isMissingLocalKey =
    integration.connected && !isInvalid && !hasLocalApiKey;

  useEffect(() => {
    setAvatarError(false);
  }, [connectedUsername]);

  const refreshStatus = useCallback(
    async (options?: { silent?: boolean; toastOnConnect?: boolean }) => {
      if (!userDetails) {
        setIntegration({ connected: false });
        setLastCheckedAt(null);
        setIsLoading(false);
        return;
      }

      if (!options?.silent) setIsLoading(true);

      try {
        const status = await bridge.hydraApi.get<RetroAchievementsIntegration>(
          RETRO_ACHIEVEMENTS_INTEGRATION_ENDPOINT
        );

        setIntegration(status);
        setLastCheckedAt(new Date().toISOString());

        if (options?.toastOnConnect && status.connected) {
          showSuccessToast(t("retroachievements_account_linked"));
        }
      } catch {
        if (!options?.silent) setIntegration({ connected: false });
      } finally {
        setIsLoading(false);
      }
    },
    [showSuccessToast, t, userDetails]
  );

  useEffect(() => {
    void refreshStatus();
  }, [refreshStatus]);

  useEffect(() => {
    return bridge.onRetroAchievementsConnected(() => {
      void refreshStatus({ silent: true, toastOnConnect: true });
    });
  }, [refreshStatus]);

  const closeDisconnectModal = () => {
    setShowDisconnectModal(false);
    setDeleteAchievementsOnDisconnect(true);
  };

  const handleConfirmDisconnect = () => {
    if (deleteAchievementsOnDisconnect) {
      setShowDisconnectModal(false);
      setShowDeleteAchievementsModal(true);
      return;
    }

    void handleDisconnect(false);
  };

  const handleDisconnect = async (deleteAchievements: boolean) => {
    setShowDisconnectModal(false);
    setShowDeleteAchievementsModal(false);
    setDeleteAchievementsOnDisconnect(true);
    setIsSubmitting(true);

    try {
      if (deleteAchievements) {
        await bridge.resetRetroAchievementsAchievements(true);
      }

      await bridge.hydraApi.delete(
        `${RETRO_ACHIEVEMENTS_INTEGRATION_ENDPOINT}?deleteAchievements=${deleteAchievements}`
      );

      if (deleteAchievements) {
        await bridge.resetRetroAchievementsAchievements();
      }

      setIntegration({ connected: false });
      setLastCheckedAt(null);
      showSuccessToast(t("retroachievements_account_unlinked"));

      await bridge
        .updateUserPreferences({
          retroAchievementsWebApiKey: null,
          retroAchievementsUsername: null,
        })
        .catch(() => {});
    } catch (error) {
      logger.error("Failed to disconnect RetroAchievements", error);
      showErrorToast(t("retroachievements_connect_error"));
    } finally {
      setIsSubmitting(false);
    }
  };

  const handleSync = async () => {
    setIsRefreshing(true);

    try {
      const status = await bridge.hydraApi.get<RetroAchievementsIntegration>(
        RETRO_ACHIEVEMENTS_INTEGRATION_ENDPOINT
      );

      setIntegration(status);
      setLastCheckedAt(new Date().toISOString());
      showSuccessToast(t("retroachievements_status_updated"));

      await bridge
        .updateUserPreferences({
          retroAchievementsUsername: status.connected ? status.username : null,
        })
        .catch(() => {});
    } catch (error) {
      logger.error("Failed to sync RetroAchievements status", error);
      showErrorToast(t("retroachievements_connect_error"));
    } finally {
      setIsRefreshing(false);
    }
  };

  const openConnectionWindow = () => {
    void bridge.openRetroAchievementsConnectionWindow();
  };

  const emulatorNote = (
    <p className="settings-retroachievements__emulator-note">
      <GuideLink
        article="retroachievements-emulators"
        title={t("retroachievements_view_guide")}
      >
        {t("retroachievements_emulator_note")}
      </GuideLink>
    </p>
  );

  const renderBody = () => {
    if (integration.connected) {
      return (
        <>
          <div className="settings-integration-card__profile">
            <div className="settings-integration-card__avatar">
              {avatarError ? (
                <PersonIcon size={AVATAR_FALLBACK_ICON_SIZE} />
              ) : (
                <img
                  src={`${RETRO_ACHIEVEMENTS_USER_PIC_URL}/${encodeURIComponent(
                    integration.username
                  )}.png`}
                  alt={integration.username}
                  onError={() => setAvatarError(true)}
                />
              )}
            </div>
            <div className="settings-integration-card__account">
              <span className="settings-integration-card__username">
                {integration.username}
              </span>
              <SettingsIntegrationLastSynced lastSyncedAt={lastCheckedAt} />
            </div>
          </div>

          {isInvalid ? (
            <p className="settings-integration-card__message">
              {t("retroachievements_invalid_credentials_description")}
            </p>
          ) : null}

          {isMissingLocalKey ? (
            <button
              type="button"
              className="settings-integration-card__message settings-retroachievements__reconnect-hint"
              onClick={openConnectionWindow}
              disabled={isSubmitting}
            >
              {t("retroachievements_missing_key_description")}
            </button>
          ) : null}

          {emulatorNote}
        </>
      );
    }

    return (
      <>
        <p className="settings-integration-card__description">
          {t("retroachievements_description")}
        </p>
        {emulatorNote}
      </>
    );
  };

  const renderActions = () => {
    if (!userDetails) {
      return (
        <Button
          data-track="sign_in"
          onClick={() => bridge.openAuthWindow(AuthPage.SignIn)}
        >
          {t("steam_sign_in")}
        </Button>
      );
    }

    if (!integration.connected) {
      return (
        <Button
          data-track="integration_connect"
          onClick={openConnectionWindow}
          disabled={isSubmitting}
        >
          <LinkExternalIcon size={STATUS_ICON_SIZE} />
          {t("integration_connect")}
        </Button>
      );
    }

    return (
      <>
        {isInvalid || isMissingLocalKey ? (
          <Button
            data-track="integration_connect"
            onClick={openConnectionWindow}
            disabled={isSubmitting}
          >
            <LinkExternalIcon size={STATUS_ICON_SIZE} />
            {t("integration_reconnect")}
          </Button>
        ) : (
          <Button
            data-track="integration_sync"
            theme="outline"
            onClick={handleSync}
            disabled={isRefreshing || isSubmitting}
          >
            <SyncIcon size={STATUS_ICON_SIZE} />
            {t("integration_sync")}
          </Button>
        )}
        <Button
          theme="danger"
          onClick={() => {
            setDeleteAchievementsOnDisconnect(true);
            setShowDisconnectModal(true);
          }}
          disabled={isSubmitting || isRefreshing}
        >
          {t("integration_disconnect")}
        </Button>
      </>
    );
  };

  const getStatus = () => {
    if (isInvalid) return t("retroachievements_status_invalid_credentials");
    if (isMissingLocalKey) return t("retroachievements_status_missing_key");
    return integration.connected
      ? t("retroachievements_status_active")
      : t("integration_status_not_connected");
  };

  const getStatusTone = () => {
    if (isInvalid || isMissingLocalKey) return "warning";
    return integration.connected ? "success" : "neutral";
  };

  return (
    <>
      <SettingsIntegrationCard
        title={t("retroachievements")}
        logo={<img src={retroAchievementsLogo} alt="" />}
        status={getStatus()}
        statusTone={getStatusTone()}
        actions={renderActions()}
        loading={isLoading}
      >
        {renderBody()}
      </SettingsIntegrationCard>

      <Modal
        visible={showDisconnectModal}
        onClose={closeDisconnectModal}
        title={t("retroachievements_disconnect_title")}
      >
        <div className="settings-retroachievements__modal">
          <p className="settings-retroachievements__modal-note">
            {t("retroachievements_disconnect_description")}
          </p>
          <CheckboxField
            label={t("retroachievements_delete_on_disconnect")}
            checked={deleteAchievementsOnDisconnect}
            onChange={() => setDeleteAchievementsOnDisconnect((prev) => !prev)}
          />
          <div className="settings-retroachievements__modal-actions">
            <Button
              theme="outline"
              onClick={closeDisconnectModal}
              disabled={isSubmitting}
            >
              {t("cancel")}
            </Button>
            <Button
              data-track="integration_disconnect"
              theme="danger"
              onClick={handleConfirmDisconnect}
              disabled={isSubmitting}
            >
              {t("integration_disconnect")}
            </Button>
          </div>
        </div>
      </Modal>

      <Modal
        visible={showDeleteAchievementsModal}
        onClose={() => setShowDeleteAchievementsModal(false)}
        title={t("retroachievements_delete_confirm_title")}
        description={t("retroachievements_delete_confirm_description")}
      >
        <div className="settings-retroachievements__modal-actions">
          <Button
            theme="outline"
            onClick={() => setShowDeleteAchievementsModal(false)}
            disabled={isSubmitting}
          >
            {t("cancel")}
          </Button>
          <Button
            theme="danger"
            onClick={() => void handleDisconnect(true)}
            disabled={isSubmitting}
          >
            {t("retroachievements_delete_confirm_button")}
          </Button>
        </div>
      </Modal>
    </>
  );
}
