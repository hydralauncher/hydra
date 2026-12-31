import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import { ChevronLeftIcon, XIcon } from "@primer/octicons-react";

interface TrayPanelProps {
  title: ReactNode;
  subtitle?: string;
  closeLabel?: string;
  compact?: boolean;
  onBack?: () => void;
  onClose: () => void;
  children: ReactNode;
  footer?: ReactNode;
}

export function TrayPanel({
  title,
  subtitle,
  closeLabel,
  compact = false,
  onBack,
  onClose,
  children,
  footer,
}: Readonly<TrayPanelProps>) {
  const { t } = useTranslation("user_profile");
  const close = closeLabel ?? t("widgets_close_panel");

  return (
    <section className={cn("tray-panel", { "tray-panel--compact": compact })}>
      <div className="tray-panel__head">
        {onBack && (
          <button
            type="button"
            className="tray-panel__icon tray-panel__back"
            onClick={onBack}
            aria-label={t("widgets_all")}
            title={t("widgets_all")}
          >
            <ChevronLeftIcon size={16} />
          </button>
        )}
        <div className="tray-panel__titles">
          <h2
            className="tray-panel__title"
            title={typeof title === "string" ? title : undefined}
          >
            {title}
          </h2>
          {subtitle && <p className="tray-panel__subtitle">{subtitle}</p>}
        </div>
        <button
          type="button"
          className="tray-panel__icon"
          onClick={onClose}
          aria-label={close}
          title={close}
        >
          <XIcon size={16} />
        </button>
      </div>
      <div className="tray-panel__body">{children}</div>
      {footer && <div className="tray-panel__foot">{footer}</div>}
    </section>
  );
}
