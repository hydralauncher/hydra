import { useCallback, useEffect, useId, useRef, useState } from "react";
import { Trans, useTranslation } from "react-i18next";

import { formatBytes } from "@shared";
import { useDownload } from "@renderer/hooks";
import { logger } from "@renderer/logger";

import { startTunnel, type TunnelHandle } from "./neo-migration-shader";
import { HydraLogo } from "./hydra-logo";

import "./neo-migration.scss";

const INSTALLER_URL =
  "https://github.com/hydralauncher/hydra-installer/releases/download/v2.0.0-beta.3/hydra-installer.exe";
const INSTALLER_FILE_NAME = "hydra-installer.exe";
const INSTALLER_OBJECT_ID = "hydra-neo-installer";
const WHATS_NEW_URL = "https://hydralauncher.gg/changelog/4.4.1";
const LEARN_MORE_URL = "https://neo.hydralauncher.gg/";

type Phase = "ready" | "downloading" | "launched" | "browser";

interface Progress {
  received: number;
  total: number;
}

const isWindowsExecutable = (bytes: Uint8Array) =>
  bytes.length > 2 && bytes[0] === 0x4d && bytes[1] === 0x5a;

async function fetchInstaller(
  onProgress: (progress: Progress) => void
): Promise<Uint8Array> {
  const response = await fetch(INSTALLER_URL, { cache: "no-store" });
  if (!response.ok || !response.body) {
    throw new Error(`Installer download failed with ${response.status}`);
  }

  const total = Number(response.headers.get("content-length")) || 0;
  const reader = response.body.getReader();
  const chunks: Uint8Array[] = [];
  let received = 0;

  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    chunks.push(value);
    received += value.byteLength;
    onProgress({ received, total });
  }

  const bytes = new Uint8Array(received);
  let offset = 0;
  for (const chunk of chunks) {
    bytes.set(chunk, offset);
    offset += chunk.byteLength;
  }

  if (!isWindowsExecutable(bytes)) {
    throw new Error("Installer download is not a Windows executable");
  }

  return bytes;
}

async function runInstaller(installerPath: string) {
  await window.electron.openGame("custom", INSTALLER_OBJECT_ID, installerPath);
  void window.electron.closeGameLauncherWindow();
}

function CheckIcon() {
  return (
    <svg viewBox="0 0 16 16" aria-hidden>
      <path d="M13.78 4.22a.75.75 0 0 1 0 1.06l-7.25 7.25a.75.75 0 0 1-1.06 0L2.22 9.28a.75.75 0 1 1 1.06-1.06L6 10.94l6.72-6.72a.75.75 0 0 1 1.06 0Z" />
    </svg>
  );
}

function CloseIcon() {
  return (
    <svg
      width="14"
      height="14"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      aria-hidden
    >
      <path d="M6 6l12 12M18 6L6 18" />
    </svg>
  );
}

interface TakeoverProps {
  phase: Phase;
  progress: Progress;
  onDownload: () => void;
  onRunAgain: () => void;
  onNotNow: () => void;
}

function NeoMigrationTakeover({
  phase,
  progress,
  onDownload,
  onRunAgain,
  onNotNow,
}: Readonly<TakeoverProps>) {
  const { t } = useTranslation("neo_migration");
  const titleId = useId();
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const tunnelRef = useRef<TunnelHandle | null>(null);

  useEffect(() => {
    if (!canvasRef.current) return;
    const tunnel = startTunnel(canvasRef.current);
    tunnelRef.current = tunnel;
    return () => {
      tunnel?.dispose();
      tunnelRef.current = null;
    };
  }, []);

  const percent =
    progress.total > 0
      ? Math.min(100, Math.round((progress.received / progress.total) * 100))
      : 0;

  useEffect(() => {
    const intensity =
      phase === "downloading"
        ? percent / 100
        : phase === "launched" || phase === "browser"
          ? 0.6
          : 0;
    tunnelRef.current?.setIntensity(intensity);
  }, [phase, percent]);

  useEffect(() => {
    if (phase !== "ready") tunnelRef.current?.surge();
  }, [phase]);

  const isGuide = phase === "launched" || phase === "browser";

  const kicker =
    phase === "launched"
      ? t("kicker_launched")
      : phase === "browser"
        ? t("kicker_browser")
        : t("kicker");

  const lead =
    phase === "launched"
      ? t("lead_launched")
      : phase === "browser"
        ? t("lead_browser")
        : t("lead");

  const primaryLabel =
    phase === "downloading"
      ? t("downloading")
      : phase === "launched"
        ? t("run_again")
        : phase === "browser"
          ? t("download_again")
          : t("download");

  const onPrimary = () => {
    tunnelRef.current?.surge();
    if (phase === "launched") onRunAgain();
    else onDownload();
  };

  const openLink = (url: string) => {
    void window.electron.openExternal(url);
  };

  return (
    <div
      className="neo-migration"
      role="dialog"
      aria-modal="true"
      aria-labelledby={titleId}
    >
      <canvas ref={canvasRef} className="neo-migration__canvas" aria-hidden />
      <div className="neo-migration__veil" />
      <div className="neo-migration__portal" aria-hidden>
        <HydraLogo />
      </div>

      <div className="neo-migration__panel">
        <span className="neo-migration__kicker">
          <span>{kicker}</span>
        </span>

        <h2 id={titleId} className="neo-migration__title">
          <b>{isGuide ? t("title_guide_a") : t("title_a")}</b>{" "}
          <span>{isGuide ? t("title_guide_b") : t("title_b")}</span>
        </h2>

        <p className="neo-migration__lead">{lead}</p>

        {phase === "ready" && (
          <ul className="neo-migration__checks">
            <li>
              <CheckIcon />
              {t("check_library")}
            </li>
            <li>
              <CheckIcon />
              {t("check_replace")}
            </li>
            <li>
              <CheckIcon />
              {t("check_signed")}
            </li>
          </ul>
        )}

        {isGuide && (
          <ol className="neo-migration__steps">
            {phase === "launched" ? (
              <li>
                <span>
                  <Trans
                    i18nKey="step_allow"
                    ns="neo_migration"
                    components={{ b: <b /> }}
                  />
                </span>
              </li>
            ) : (
              <li>
                <span>
                  <Trans
                    i18nKey="step_open_download"
                    ns="neo_migration"
                    components={{ b: <b /> }}
                  />
                </span>
              </li>
            )}
            <li>
              <span>
                <Trans
                  i18nKey="step_install"
                  ns="neo_migration"
                  components={{ b: <b /> }}
                />
              </span>
            </li>
            <li>
              <span>
                <Trans
                  i18nKey="step_replace"
                  ns="neo_migration"
                  components={{ b: <b /> }}
                />
              </span>
            </li>
          </ol>
        )}

        {phase === "downloading" && (
          <div className="neo-migration__progress">
            <div className="neo-migration__progress-row">
              <span>
                {progress.total > 0
                  ? t("progress_bytes", {
                      received: formatBytes(progress.received),
                      total: formatBytes(progress.total),
                    })
                  : formatBytes(progress.received)}
              </span>
              <b>{percent}%</b>
            </div>
            <div
              className="neo-migration__track"
              role="progressbar"
              aria-label={t("progress_label")}
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={percent}
            >
              <i style={{ width: `${percent}%` }} />
            </div>
          </div>
        )}

        <div className="neo-migration__actions">
          <button
            type="button"
            className="neo-migration__primary"
            onClick={onPrimary}
            disabled={phase === "downloading"}
          >
            {primaryLabel}
          </button>
          <button
            type="button"
            className="neo-migration__ghost"
            onClick={onNotNow}
          >
            {t("not_now")}
          </button>
          <div className="neo-migration__links">
            <button type="button" onClick={() => openLink(WHATS_NEW_URL)}>
              {t("whats_new")}
            </button>
            <button type="button" onClick={() => openLink(LEARN_MORE_URL)}>
              {t("learn_more")}
            </button>
          </div>
        </div>
      </div>

      <div
        className="neo-migration__line"
        style={{ width: phase === "downloading" ? `${percent}%` : 0 }}
        aria-hidden
      />
    </div>
  );
}

interface BannerProps {
  onOpen: () => void;
  onHide: () => void;
}

function NeoMigrationBanner({ onOpen, onHide }: Readonly<BannerProps>) {
  const { t } = useTranslation("neo_migration");

  return (
    <div className="neo-migration-banner" role="status">
      <b>{t("banner_title")}</b>
      <span>{t("banner_text")}</span>
      <button
        type="button"
        className="neo-migration-banner__open"
        onClick={onOpen}
      >
        {t("banner_download")}
      </button>
      <button
        type="button"
        className="neo-migration-banner__hide"
        onClick={onHide}
        aria-label={t("banner_hide")}
      >
        <CloseIcon />
      </button>
    </div>
  );
}

export function NeoMigration() {
  const { lastPacket } = useDownload();
  const [phase, setPhase] = useState<Phase>("ready");
  const [progress, setProgress] = useState<Progress>({
    received: 0,
    total: 0,
  });
  const [isDismissed, setIsDismissed] = useState(false);
  const [isForcedOpen, setIsForcedOpen] = useState(false);
  const [isBannerHidden, setIsBannerHidden] = useState(false);
  const installerPathRef = useRef<string | null>(null);

  const openInBrowser = useCallback(() => {
    setPhase("browser");
    void window.electron.openExternal(INSTALLER_URL);
  }, []);

  const download = useCallback(async () => {
    setPhase("downloading");
    setProgress({ received: 0, total: 0 });

    try {
      const bytes = await fetchInstaller(setProgress);
      const installerPath = await window.electron.saveTempFile(
        INSTALLER_FILE_NAME,
        bytes
      );
      installerPathRef.current = installerPath;
      await runInstaller(installerPath);
      setPhase("launched");
    } catch (error) {
      logger.error("Failed to download and run the Hydra Neo installer", error);
      openInBrowser();
    }
  }, [openInBrowser]);

  const runAgain = useCallback(async () => {
    const installerPath = installerPathRef.current;
    if (!installerPath) {
      void download();
      return;
    }

    try {
      await runInstaller(installerPath);
    } catch (error) {
      logger.error("Failed to reopen the Hydra Neo installer", error);
      void download();
    }
  }, [download]);

  if (window.electron.platform !== "win32") return null;

  const isGameDownloading = Boolean(lastPacket);
  const isBusy = phase !== "ready";
  const showTakeover =
    isForcedOpen || (!isDismissed && (isBusy || !isGameDownloading));

  if (showTakeover) {
    return (
      <NeoMigrationTakeover
        phase={phase}
        progress={progress}
        onDownload={() => void download()}
        onRunAgain={() => void runAgain()}
        onNotNow={() => {
          setIsDismissed(true);
          setIsForcedOpen(false);
        }}
      />
    );
  }

  if (isBannerHidden) return null;

  return (
    <NeoMigrationBanner
      onOpen={() => setIsForcedOpen(true)}
      onHide={() => setIsBannerHidden(true)}
    />
  );
}
