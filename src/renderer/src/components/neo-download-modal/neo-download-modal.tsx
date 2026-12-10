import { useCallback, useEffect, useId, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Trans, useTranslation } from "react-i18next";
import { XIcon } from "@primer/octicons-react";
import cn from "classnames";

import neoHero from "@renderer/assets/neo-hero.jpg";
import { useToast } from "@renderer/hooks";

import { Backdrop } from "../backdrop/backdrop";

import "./neo-download-modal.scss";

const CLOSE_ANIMATION_MS = 200;

// hydra-installer v2.0.0-beta.3, code-signed by HYDRA SOFTWARE LTDA. It
// installs the newest Neo release from the signed feed, so a newer Neo never
// needs a newer installer link.
const INSTALLER_URL =
  "https://github.com/hydralauncher/hydra-installer/releases/download/v2.0.0-beta.3/hydra-installer.exe";
const INSTALLER_FILE_NAME = "hydra-installer.exe";
const INSTALLER_VERSION = "2.0.0-beta.3";
const INSTALLER_SIZE = "724 KB";

function BugIcon() {
  return (
    <svg
      className="neo-download-modal__inline-icon"
      width="14"
      height="14"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
      strokeLinecap="round"
      aria-hidden
    >
      <path d="M5.5 5.5a2.5 2.5 0 0 1 5 0" />
      <rect x="4.5" y="5.5" width="7" height="8" rx="3.5" />
      <path d="M8 8v5.5M2.5 8.5h2M11.5 8.5h2M3 12.5l1.8-1M13 12.5l-1.8-1M3.5 4.5l1.5 1.2M12.5 4.5l-1.5 1.2" />
    </svg>
  );
}

export interface NeoDownloadModalProps {
  visible: boolean;
  onClose: () => void;
}

function NeoDownloadDialog({
  onClose,
}: Readonly<Omit<NeoDownloadModalProps, "visible">>) {
  const { t } = useTranslation("sidebar");
  const { showErrorToast } = useToast();
  const titleId = useId();
  const dialogRef = useRef<HTMLDialogElement>(null);
  const [isClosing, setIsClosing] = useState(false);
  const [hasStarted, setHasStarted] = useState(false);

  const close = useCallback(() => {
    setIsClosing(true);
    setTimeout(onClose, CLOSE_ANIMATION_MS);
  }, [onClose]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") close();
    };
    const onPointerDown = (event: PointerEvent) => {
      if (!dialogRef.current?.contains(event.target as Node)) close();
    };

    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("pointerdown", onPointerDown, true);

    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("pointerdown", onPointerDown, true);
    };
  }, [close]);

  // The browser downloads the file: the installed app's main process can't be
  // changed by an over-the-air renderer update.
  const download = () => {
    window.electron
      .openExternal(INSTALLER_URL)
      .then(() => setHasStarted(true))
      .catch(() => showErrorToast(t("neo_download_failed")));
  };

  return createPortal(
    <Backdrop isClosing={isClosing}>
      <dialog
        ref={dialogRef}
        className={cn("modal", "neo-download-modal", {
          "modal--closing": isClosing,
        })}
        open
        aria-modal="true"
        aria-labelledby={titleId}
        data-hydra-dialog
      >
        <button
          type="button"
          className="neo-download-modal__close"
          onClick={close}
          aria-label={t("neo_download_close")}
        >
          <XIcon size={16} />
        </button>

        <div className="neo-download-modal__hero">
          <img src={neoHero} alt="" />
        </div>

        <div className="neo-download-modal__body">
          <p className="neo-download-modal__eyebrow">
            <span className="neo-download-modal__diamond" aria-hidden />
            {t("neo_download_eyebrow")}
          </p>

          <h2 id={titleId} className="neo-download-modal__title">
            {t("neo_download_title")}
          </h2>

          <p className="neo-download-modal__text">
            {t("neo_download_description")}
          </p>

          {hasStarted ? (
            <div className="neo-download-modal__started" role="status">
              <p className="neo-download-modal__started-title">
                {t("neo_download_started_title")}
              </p>
              <p className="neo-download-modal__started-text">
                {t("neo_download_started_description", {
                  file: INSTALLER_FILE_NAME,
                })}
              </p>
              <button
                type="button"
                className="neo-download-modal__again"
                onClick={download}
              >
                {t("neo_download_again")}
              </button>
            </div>
          ) : (
            <div className="neo-download-modal__action">
              <button
                type="button"
                className="neo-download-modal__cta"
                onClick={download}
              >
                <svg
                  width="14"
                  height="14"
                  viewBox="0 0 16 16"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="1.8"
                  aria-hidden
                >
                  <path
                    d="M8 2.5v8M4.5 7 8 10.5 11.5 7M3 13.5h10"
                    strokeLinecap="round"
                    strokeLinejoin="round"
                  />
                </svg>
                {t("neo_download_confirm")}
              </button>
              <span className="neo-download-modal__meta">
                {INSTALLER_FILE_NAME} · {INSTALLER_VERSION} · {INSTALLER_SIZE}
              </span>
            </div>
          )}

          <section className="neo-download-modal__section">
            <p className="neo-download-modal__label">
              {t("neo_download_before_title")}
            </p>
            <ol className="neo-download-modal__steps">
              <li className="neo-download-modal__step">
                <span className="neo-download-modal__number">01</span>
                <span>{t("neo_download_step_close_hydra")}</span>
              </li>
              <li className="neo-download-modal__step">
                <span className="neo-download-modal__number">02</span>
                <span>{t("neo_download_step_side_by_side")}</span>
              </li>
              <li className="neo-download-modal__step">
                <span className="neo-download-modal__number">03</span>
                <span>
                  <Trans
                    i18nKey="neo_download_step_feedback"
                    ns="sidebar"
                    components={{ bug: <BugIcon /> }}
                  />
                </span>
              </li>
            </ol>
            <p className="neo-download-modal__footnote">
              {t("neo_download_uninstall")}
            </p>
          </section>
        </div>
      </dialog>
    </Backdrop>,
    document.body
  );
}

export function NeoDownloadModal({
  visible,
  ...props
}: Readonly<NeoDownloadModalProps>) {
  if (!visible) return null;

  return <NeoDownloadDialog {...props} />;
}
