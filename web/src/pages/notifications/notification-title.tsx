import type { ReactNode } from "react";
import { Link } from "react-router";

const isExternalUrl = (target: string) => /^https?:\/\//i.test(target);

interface NotificationTitleProps {
  /** Where the notification leads, as an app path or a web URL. */
  target?: string | null;
  /** For a notification that opens something in place (a gift modal). */
  onOpen?: () => void;
  /** Runs when the notification is opened, in this tab or a new one. */
  onActivate: () => void;
  children: ReactNode;
}

/**
 * The notification's title, as the control that opens it: a link to its
 * destination, a button when it opens in place, or plain text. Its hit area
 * stretches over the whole item (see .notification-item__target), so the
 * item's other buttons stay siblings instead of nesting inside it.
 */
export function NotificationTitle({
  target,
  onOpen,
  onActivate,
  children,
}: Readonly<NotificationTitleProps>) {
  const className = "notification-item__title notification-item__target";

  if (onOpen) {
    return (
      <button
        data-track="notification_open"
        type="button"
        className={className}
        onClick={() => {
          onActivate();
          onOpen();
        }}
      >
        {children}
      </button>
    );
  }

  if (target) {
    const handleAuxClick = (event: React.MouseEvent) => {
      if (event.button === 1) onActivate();
    };

    if (isExternalUrl(target)) {
      return (
        <a
          data-track="notification_open"
          href={target}
          target="_blank"
          rel="noopener noreferrer"
          className={className}
          onClick={onActivate}
          onAuxClick={handleAuxClick}
        >
          {children}
        </a>
      );
    }

    return (
      <Link
        data-track="notification_open"
        to={target}
        className={className}
        onClick={onActivate}
        onAuxClick={handleAuxClick}
      >
        {children}
      </Link>
    );
  }

  return <span className="notification-item__title">{children}</span>;
}
