import { useTranslation } from "react-i18next";

import {
  HYDRA_DESKTOP_DOWNLOAD_URL,
  HYDRA_HELP_CENTER_URL,
  HYDRA_PRIVACY_URL,
  HYDRA_TERMS_URL,
} from "@shared";

import "./app-footer.scss";

/** The small footer under every page: the desktop app, help and legal. */
export function AppFooter() {
  const { t } = useTranslation("app_shell");

  const links = [
    {
      href: HYDRA_DESKTOP_DOWNLOAD_URL,
      label: t("get_desktop"),
      track: "get_desktop",
    },
    {
      href: HYDRA_HELP_CENTER_URL,
      label: t("help_center"),
      track: "help_center",
    },
    { href: HYDRA_TERMS_URL, label: t("terms") },
    { href: HYDRA_PRIVACY_URL, label: t("privacy") },
  ];

  return (
    <footer className="app-footer">
      <div className="app-footer__content">
        <span className="app-footer__label">{t("footer_label")}</span>
        <ul className="app-footer__links">
          {links.map((link) => (
            <li key={link.href}>
              <a
                data-track={link.track}
                href={link.href}
                target="_blank"
                rel="noopener noreferrer"
              >
                {link.label}
              </a>
            </li>
          ))}
        </ul>
      </div>
    </footer>
  );
}
