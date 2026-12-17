import { useEffect, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import { XIcon } from "@primer/octicons-react";
import "./side-panel.scss";

interface SidePanelProps {
  label: string;
  title: string;
  subtitle: string;
  onClose: () => void;
  children: ReactNode;
  after?: ReactNode;
  footer?: ReactNode;
}

const SHELL_SELECTOR = ".app-shell";
const OPEN_CLASS = "pw-side-open";

export function SidePanel({
  label,
  title,
  subtitle,
  onClose,
  children,
  after,
  footer,
}: Readonly<SidePanelProps>) {
  const { t } = useTranslation("user_profile");
  const [shell] = useState(() => document.querySelector(SHELL_SELECTOR));
  const [entering] = useState(
    () => !document.body.classList.contains(OPEN_CLASS)
  );

  useEffect(() => {
    document.body.classList.add(OPEN_CLASS);
    return () => document.body.classList.remove(OPEN_CLASS);
  }, []);

  const panel = (
    <aside
      className={entering ? "pw-side pw-side--enter" : "pw-side"}
      aria-label={label}
    >
      <section className="pn" aria-label={label}>
        <div className="pn__h">
          <div className="pn__titles">
            <h2 className="pn__t">{title}</h2>
            <p className="pn__s">{subtitle}</p>
          </div>
          <button
            type="button"
            className="btn btn-icon xb"
            onClick={onClose}
            aria-label={t("widgets_close_panel")}
            title={t("widgets_close_panel")}
          >
            <XIcon size={16} />
          </button>
        </div>
        <div className="pn__b">{children}</div>
        {after}
        {footer && <div className="pn__f">{footer}</div>}
      </section>
    </aside>
  );

  return createPortal(panel, shell ?? document.body);
}
