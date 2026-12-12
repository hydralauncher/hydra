import { useCallback } from "react";
import {
  XIcon,
  DownloadIcon,
  PackageIcon,
  SyncIcon,
  TrophyIcon,
  ClockIcon,
} from "@primer/octicons-react";
import { useTranslation } from "react-i18next";
import { toAppPath } from "@shared";
import { useDate } from "@renderer/hooks";
import cn from "classnames";

import type { LocalNotification } from "@types";
import { NotificationTitle } from "./notification-title";
import "./notification-item.scss";

interface LocalNotificationItemProps {
  notification: LocalNotification;
  onDismiss: (id: string) => void;
  onMarkAsRead: (id: string) => void;
}

export function LocalNotificationItem({
  notification,
  onDismiss,
  onMarkAsRead,
}: Readonly<LocalNotificationItemProps>) {
  const { t } = useTranslation("notifications_page");
  const { formatDistance } = useDate();

  const target = notification.url ? toAppPath(notification.url) : null;

  const markAsRead = useCallback(() => {
    if (!notification.isRead) {
      onMarkAsRead(notification.id);
    }
  }, [notification.id, notification.isRead, onMarkAsRead]);

  const handleDismiss = useCallback(
    (e: React.MouseEvent) => {
      e.stopPropagation();
      onDismiss(notification.id);
    },
    [notification.id, onDismiss]
  );

  const getIcon = () => {
    switch (notification.type) {
      case "DOWNLOAD_COMPLETE":
        return <DownloadIcon size={24} />;
      case "EXTRACTION_COMPLETE":
        return <PackageIcon size={24} />;
      case "UPDATE_AVAILABLE":
        return <SyncIcon size={24} />;
      case "ACHIEVEMENT_UNLOCKED":
        return <TrophyIcon size={24} />;
      case "SCAN_GAMES_COMPLETE":
        return <SyncIcon size={24} />;
      default:
        return <DownloadIcon size={24} />;
    }
  };

  return (
    // Same structure as NotificationItem: the title is the stretched link,
    // the dismiss button its sibling.
    <article
      className={cn("notification-item", {
        "notification-item--unread": !notification.isRead,
      })}
      onClick={target ? undefined : markAsRead}
    >
      <div className="notification-item__picture">
        {notification.pictureUrl ? (
          <img src={notification.pictureUrl} alt="" />
        ) : (
          getIcon()
        )}
      </div>

      <div className="notification-item__content">
        <NotificationTitle target={target} onActivate={markAsRead}>
          {notification.title}
        </NotificationTitle>
        <span className="notification-item__description">
          {notification.description}
        </span>
        <span className="notification-item__time">
          <ClockIcon size={12} />
          {formatDistance(new Date(notification.createdAt), new Date())}
        </span>
      </div>

      <button
        type="button"
        className="notification-item__dismiss"
        onClick={handleDismiss}
        title={t("dismiss")}
        aria-label={t("dismiss")}
      >
        <XIcon size={16} />
      </button>
    </article>
  );
}
