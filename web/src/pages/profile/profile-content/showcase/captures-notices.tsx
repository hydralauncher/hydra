import { useEffect, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import {
  AlertIcon,
  LockIcon,
  PeopleIcon,
  SyncIcon,
  TrashIcon,
  XIcon,
  type Icon,
} from "@primer/octicons-react";
import { Button } from "@renderer/components";
import { useToast } from "@renderer/hooks";
import { bridge } from "@renderer/platform";
import { getSouvenirSyncMessage } from "@shared";
import type {
  AchievementSouvenirSyncItem,
  AchievementSouvenirSyncStatus,
  ProfileVisibility,
} from "@types";
import { SouvenirSyncCleanupModal } from "../souvenir-sync-cleanup-modal";
import "./captures-notices.scss";

const getAcknowledgementKey = (userId: string) =>
  `souvenir-visibility-acknowledged:${userId}`;

interface CapturesNoticeProps {
  icon: Icon;
  title: string;
  description?: string;
  children?: ReactNode;
}

export function CapturesNotice({
  icon: NoticeIcon,
  title,
  description,
  children,
}: Readonly<CapturesNoticeProps>) {
  return (
    <aside className="captures-notice">
      <NoticeIcon size={18} className="captures-notice__icon" />
      <div className="captures-notice__copy">
        <strong>{title}</strong>
        {description && <span>{description}</span>}
      </div>
      {children}
    </aside>
  );
}

interface PrivacyNoticeProps {
  userId: string;
  visibility: ProfileVisibility;
}

function PrivacyNotice({ userId, visibility }: Readonly<PrivacyNoticeProps>) {
  const { t } = useTranslation("user_profile");
  const [acknowledged, setAcknowledged] = useState(() =>
    localStorage.getItem(getAcknowledgementKey(userId))
  );

  const acknowledge = () => {
    localStorage.setItem(getAcknowledgementKey(userId), visibility);
    setAcknowledged(visibility);
  };

  useEffect(() => {
    if (visibility !== "PUBLIC") return;
    localStorage.setItem(getAcknowledgementKey(userId), visibility);
    setAcknowledged(visibility);
  }, [userId, visibility]);

  if (visibility === "PUBLIC" || acknowledged === visibility) return null;

  const name = visibility === "PRIVATE" ? "private" : "friends";
  const dismissLabel = t("dismiss_souvenirs_visibility_notice");

  return (
    <CapturesNotice
      icon={visibility === "PRIVATE" ? LockIcon : PeopleIcon}
      title={t(`souvenirs_visibility_${name}_title`)}
      description={t(`souvenirs_visibility_${name}_description`)}
    >
      <button
        type="button"
        className="captures-notice__dismiss"
        title={dismissLabel}
        aria-label={dismissLabel}
        onClick={acknowledge}
      >
        <XIcon size={16} />
      </button>
    </CapturesNotice>
  );
}

function SyncNotice({ onSynced }: Readonly<{ onSynced: () => void }>) {
  const { t } = useTranslation("settings");
  const { showErrorToast, showSuccessToast } = useToast();
  const [status, setStatus] = useState<AchievementSouvenirSyncStatus>({
    pendingCount: 0,
    failedCount: 0,
    errorCodes: [],
  });
  const [isRetrying, setIsRetrying] = useState(false);
  const [isLoadingDetails, setIsLoadingDetails] = useState(false);
  const [isCleaning, setIsCleaning] = useState(false);
  const [cleanupItems, setCleanupItems] = useState<
    AchievementSouvenirSyncItem[]
  >([]);
  const [isCleanupVisible, setIsCleanupVisible] = useState(false);

  useEffect(() => {
    void bridge.getAchievementSouvenirSyncStatus().then(setStatus);
    const unsubscribeStatus = bridge.onAchievementSouvenirSyncStatus(setStatus);
    const unsubscribeCompleted =
      bridge.onAchievementSouvenirSyncCompleted(onSynced);
    const unsubscribeMissing = bridge.onAchievementSouvenirScreenshotsMissing(
      (count) =>
        showErrorToast(t("souvenir_sync_screenshot_missing", { count }))
    );

    return () => {
      unsubscribeStatus();
      unsubscribeCompleted();
      unsubscribeMissing();
    };
  }, [onSynced, showErrorToast, t]);

  const retry = async () => {
    setIsRetrying(true);
    try {
      const result = await bridge.retryAchievementSouvenirSync();
      setStatus(result.status);
      if (result.missingScreenshotCount > 0) return;

      const remainingCount =
        result.status.pendingCount + result.status.failedCount;
      if (remainingCount === 0) {
        showSuccessToast(t("souvenir_sync_retry_succeeded"));
      } else {
        const message = getSouvenirSyncMessage(result.status);
        showErrorToast(t(message.key, { count: remainingCount }));
      }
    } catch {
      const currentStatus = await bridge
        .getAchievementSouvenirSyncStatus()
        .catch(() => null);
      if (currentStatus) setStatus(currentStatus);
      showErrorToast(t("souvenir_sync_retry_failed"));
    } finally {
      setIsRetrying(false);
    }
  };

  const openCleanup = async () => {
    setIsLoadingDetails(true);
    try {
      const details = await bridge.getAchievementSouvenirSyncDetails();
      setStatus(details.status);
      setCleanupItems(details.items);
      setIsCleanupVisible(details.items.length > 0);
    } catch {
      showErrorToast(t("souvenir_sync_cleanup_load_failed"));
    } finally {
      setIsLoadingDetails(false);
    }
  };

  const cleanUp = async () => {
    if (isCleaning) return;

    setIsCleaning(true);
    try {
      const result = await bridge.cleanupAchievementSouvenirSync();
      setStatus(result.status);
      setIsCleanupVisible(false);
      setCleanupItems([]);

      if (result.failedFilePaths.length > 0) {
        showErrorToast(
          t("souvenir_sync_cleanup_files_failed", {
            count: result.failedFilePaths.length,
          })
        );
      } else {
        showSuccessToast(
          t("souvenir_sync_cleanup_succeeded", { count: result.deletedCount })
        );
      }
    } catch {
      showErrorToast(t("souvenir_sync_cleanup_failed"));
    } finally {
      setIsCleaning(false);
    }
  };

  const message = getSouvenirSyncMessage(status);
  const isBusy = isRetrying || isLoadingDetails;

  return (
    <>
      {(status.pendingCount > 0 || status.failedCount > 0) && (
        <CapturesNotice
          icon={AlertIcon}
          title={t(message.titleKey)}
          description={t(message.key, { count: message.count })}
        >
          <div className="captures-notice__actions">
            {status.pendingCount > 0 && (
              <Button
                theme="outline"
                disabled={isBusy}
                onClick={() => void retry()}
              >
                <SyncIcon
                  size={14}
                  className={cn({
                    "captures-notice__spinner": isRetrying,
                  })}
                />
                {t("retry_souvenir_sync")}
              </Button>
            )}
            <Button
              theme="outline"
              disabled={isBusy}
              onClick={() => void openCleanup()}
            >
              <TrashIcon size={14} />
              {t("clean_up_souvenir_sync")}
            </Button>
          </div>
        </CapturesNotice>
      )}

      <SouvenirSyncCleanupModal
        visible={isCleanupVisible}
        items={cleanupItems}
        isDeleting={isCleaning}
        onClose={() => {
          if (!isCleaning) setIsCleanupVisible(false);
        }}
        onConfirm={() => void cleanUp()}
      />
    </>
  );
}

interface CapturesNoticesProps extends PrivacyNoticeProps {
  hasCloud: boolean;
  hasReachedLimit: boolean;
  onSynced: () => void;
}

export function CapturesNotices({
  userId,
  visibility,
  hasCloud,
  hasReachedLimit,
  onSynced,
}: Readonly<CapturesNoticesProps>) {
  const { t } = useTranslation("user_profile");

  return (
    <>
      {hasCloud && <PrivacyNotice userId={userId} visibility={visibility} />}
      {hasReachedLimit && (
        <CapturesNotice
          icon={AlertIcon}
          title={t("souvenir_limit_reached_title")}
          description={t("souvenir_limit_reached_description")}
        />
      )}
      {hasCloud && <SyncNotice onSynced={onSynced} />}
    </>
  );
}
