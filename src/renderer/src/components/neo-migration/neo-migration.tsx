import { useCallback, useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";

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
const CLOSE_DELAY_MS = 1500;

type Phase =
  | "ready"
  | "downloading"
  | "download_failed"
  | "opening"
  | "open_failed"
  | "closing";

type StepState = "pending" | "active" | "done" | "failed";

interface Progress {
  received: number;
  total: number;
}

const STEP_STATES: Record<Phase, [StepState, StepState, StepState]> = {
  ready: ["pending", "pending", "pending"],
  downloading: ["active", "pending", "pending"],
  download_failed: ["failed", "pending", "pending"],
  opening: ["done", "active", "pending"],
  open_failed: ["done", "failed", "pending"],
  closing: ["done", "done", "active"],
};

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

async function downloadInstaller(
  onProgress: (progress: Progress) => void
): Promise<string> {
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

  if (received === 0) throw new Error("Installer download was empty");

  const bytes = new Uint8Array(received);
  let offset = 0;
  for (const chunk of chunks) {
    bytes.set(chunk, offset);
    offset += chunk.byteLength;
  }

  return window.electron.saveTempFile(INSTALLER_FILE_NAME, bytes);
}

async function openInstaller(installerPath: string) {
  let wasNotFound = false;
  const unsubscribe = window.electron.onGameExecutableNotFound(
    (_shop, objectId) => {
      if (objectId === INSTALLER_OBJECT_ID) wasNotFound = true;
    }
  );

  try {
    await window.electron.openGame(
      "custom",
      INSTALLER_OBJECT_ID,
      installerPath
    );
  } finally {
    unsubscribe();
    void window.electron.closeGameLauncherWindow();
  }

  if (wasNotFound) throw new Error("Installer file was not found");
}

async function quitHydra() {
  await window.electron.updateUserPreferences({
    preferQuitInsteadOfHiding: true,
  });
  await window.electron.closeMainWindow();
}

function StepMarker({ state, index }: { state: StepState; index: number }) {
  if (state === "done") {
    return (
      <svg viewBox="0 0 16 16" aria-hidden>
        <path d="M13.78 4.22a.75.75 0 0 1 0 1.06l-7.25 7.25a.75.75 0 0 1-1.06 0L2.22 9.28a.75.75 0 1 1 1.06-1.06L6 10.94l6.72-6.72a.75.75 0 0 1 1.06 0Z" />
      </svg>
    );
  }

  if (state === "failed") {
    return (
      <svg viewBox="0 0 16 16" aria-hidden>
        <path d="M3.72 3.72a.75.75 0 0 1 1.06 0L8 6.94l3.22-3.22a.75.75 0 1 1 1.06 1.06L9.06 8l3.22 3.22a.75.75 0 1 1-1.06 1.06L8 9.06l-3.22 3.22a.75.75 0 0 1-1.06-1.06L6.94 8 3.72 4.78a.75.75 0 0 1 0-1.06Z" />
      </svg>
    );
  }

  return <span>{index + 1}</span>;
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
  onInstall: () => void;
  onNotNow: () => void;
}

function NeoMigrationTakeover({
  phase,
  progress,
  onInstall,
  onNotNow,
}: Readonly<TakeoverProps>) {
  const { t } = useTranslation("neo_migration");
  const titleId = useId();
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const tunnelRef = useRef<TunnelHandle | null>(null);
  const [hasTunnel, setHasTunnel] = useState(true);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const tunnel = startTunnel(canvas);
    tunnelRef.current = tunnel;
    setHasTunnel(tunnel !== null);
    const onContextLost = () => setHasTunnel(false);
    canvas.addEventListener("webglcontextlost", onContextLost);
    return () => {
      canvas.removeEventListener("webglcontextlost", onContextLost);
      tunnel?.dispose();
      tunnelRef.current = null;
    };
  }, []);

  const percent =
    progress.total > 0
      ? Math.min(100, Math.round((progress.received / progress.total) * 100))
      : 0;

  useEffect(() => {
    const intensity: Record<Phase, number> = {
      ready: 0,
      downloading: progress.total > 0 ? percent / 100 : 0.3,
      download_failed: 0,
      opening: 0.8,
      open_failed: 0,
      closing: 1,
    };
    tunnelRef.current?.setIntensity(intensity[phase]);
  }, [phase, percent, progress.total]);

  useEffect(() => {
    if (phase === "downloading" || phase === "closing") {
      tunnelRef.current?.surge();
    }
  }, [phase]);

  const isWorking =
    phase === "downloading" || phase === "opening" || phase === "closing";
  const hasFailed = phase === "download_failed" || phase === "open_failed";
  const stepStates = STEP_STATES[phase];

  const primaryLabel: Record<Phase, string> = {
    ready: t("install"),
    downloading: t("downloading"),
    download_failed: t("retry"),
    opening: t("opening"),
    open_failed: t("retry"),
    closing: t("closing"),
  };

  const openLink = (url: string) => {
    void window.electron.openExternal(url);
  };

  return (
    <div
      className={cn("neo-migration", {
        "neo-migration--static": !hasTunnel,
      })}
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
        <span
          className={cn("neo-migration__kicker", {
            "neo-migration__kicker--error": hasFailed,
          })}
        >
          <span>{t(`kicker_${phase}`)}</span>
        </span>

        <h2 id={titleId} className="neo-migration__title">
          <b>{t("title_a")}</b> <span>{t("title_b")}</span>
        </h2>

        <p className="neo-migration__lead" aria-live="polite">
          {t(`lead_${phase}`)}
        </p>

        <ol className="neo-migration__steps">
          {(["step_download", "step_open", "step_close"] as const).map(
            (key, index) => (
              <li
                key={key}
                className={`neo-migration__step neo-migration__step--${stepStates[index]}`}
              >
                <span className="neo-migration__marker">
                  <StepMarker state={stepStates[index]} index={index} />
                </span>
                <span>{t(key)}</span>
              </li>
            )
          )}
        </ol>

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
              {progress.total > 0 && <b>{percent}%</b>}
            </div>
            <div
              className={cn("neo-migration__track", {
                "neo-migration__track--indeterminate": progress.total === 0,
              })}
              role="progressbar"
              aria-label={t("progress_label")}
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={progress.total > 0 ? percent : undefined}
            >
              <i
                style={
                  progress.total > 0 ? { width: `${percent}%` } : undefined
                }
              />
            </div>
          </div>
        )}

        <div className="neo-migration__actions">
          <button
            type="button"
            className="neo-migration__primary"
            onClick={() => {
              tunnelRef.current?.surge();
              onInstall();
            }}
            disabled={isWorking}
          >
            {primaryLabel[phase]}
          </button>
          {phase !== "opening" && phase !== "closing" && (
            <button
              type="button"
              className="neo-migration__ghost"
              onClick={onNotNow}
            >
              {t("not_now")}
            </button>
          )}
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
        style={{
          width:
            phase === "downloading"
              ? `${percent}%`
              : phase === "opening" || phase === "closing"
                ? "100%"
                : 0,
        }}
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
        {t("banner_install")}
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
  const isRunningRef = useRef(false);

  const install = useCallback(async () => {
    if (isRunningRef.current) return;
    isRunningRef.current = true;

    try {
      let installerPath = installerPathRef.current;

      if (!installerPath) {
        setPhase("downloading");
        setProgress({ received: 0, total: 0 });
        try {
          installerPath = await downloadInstaller(setProgress);
          installerPathRef.current = installerPath;
        } catch (error) {
          logger.error("Failed to download the Hydra Neo installer", error);
          setPhase("download_failed");
          return;
        }
      }

      setPhase("opening");
      try {
        await openInstaller(installerPath);
      } catch (error) {
        logger.error("Failed to open the Hydra Neo installer", error);
        installerPathRef.current = null;
        setPhase("open_failed");
        return;
      }

      setPhase("closing");
      await wait(CLOSE_DELAY_MS);
      await quitHydra();
    } finally {
      isRunningRef.current = false;
    }
  }, []);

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
        onInstall={() => void install()}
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
