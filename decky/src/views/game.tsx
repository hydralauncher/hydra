import { ButtonItem, Field, Focusable, PanelSection, PanelSectionRow, ToggleField } from "@decky/ui";
import { useEffect, useState } from "react";
import {
  getCloudStatus,
  resolveCloud,
  setCloudAutomatic,
  syncCloud,
  type Answer,
  type Cloud,
} from "../backend";
import { cloudLine, formatDay, formatPlaytime, heroUrl } from "../format";
import { loadSaves } from "../sessions";
import { findGame, needsFolder, useStore, type SyncKind } from "../store";
import { click, type Button } from "../usage";
import { ATTENTION } from "./rows";
import { SaveFolderNeeded, SaveFolders } from "./saves";

const FAILURES: Record<string, string> = {
  launcher_running: "Close Hydra on the desktop, then try again.",
  offline: "No connection. Try again later.",
  game_running: "Quit the game first.",
};

function syncKind(state: Cloud["state"]): SyncKind {
  if (state === "local-ahead" || state === "untracked") return "upload";
  if (state === "remote-ahead") return "restore";
  return "sync";
}

export function GamePage({ gameKey }: { gameKey: string }) {
  const game = useStore((state) => findGame(state, gameKey));
  const running = useStore((state) => !!state.sessions[gameKey]);
  const folderNeeded = useStore((state) => needsFolder(state, gameKey));
  const files = useStore((state) => state.sessionFiles[gameKey]);
  const setRoute = useStore((state) => state.setRoute);
  const updateCloud = useStore((state) => state.updateCloud);
  const setSyncing = useStore((state) => state.setSyncing);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);

  // The row came from the cached list. Ask for the save's real state, then
  // where it is kept.
  useEffect(() => {
    let alive = true;
    void getCloudStatus(gameKey).then(async (answer) => {
      if (!alive || !answer.ok) return;
      updateCloud(gameKey, answer.data);
      if (answer.data.available) await loadSaves(gameKey);
    });
    return () => {
      alive = false;
    };
  }, [gameKey, updateCloud]);

  if (!game) return null;

  const cloud = game.cloud;
  const custom = game.shop === "custom";
  // The words of the add dialog's design for a custom game without Hydra Cloud.
  const line =
    custom && cloud && !cloud.available && cloud.reason === "no_subscription"
      ? {
          label: "Subscription required",
          detail: "Cloud saves require an active Hydra Cloud subscription.",
          attention: true,
        }
      : cloudLine(cloud);
  const hero = heroUrl(game);

  // `kind`: what the call moves, for the button on Steam's game page.
  const run = async (button: Button, call: () => Promise<Answer<Cloud>>, kind?: SyncKind) => {
    click(button);
    setBusy(true);
    setFailure(null);
    if (kind) setSyncing(gameKey, kind);
    const answer = await call();
    if (kind) setSyncing(gameKey, null);
    setBusy(false);
    if (answer.ok) {
      updateCloud(gameKey, answer.data);
    } else {
      setFailure(FAILURES[answer.error] ?? answer.message ?? "Something went wrong.");
    }
  };

  return (
    <Focusable
      onCancelButton={() => {
        click("back");
        setRoute({ name: "home" });
      }}
    >
      <PanelSection>
        {hero && (
          <PanelSectionRow>
            <img
              src={hero}
              alt=""
              style={{ width: "100%", aspectRatio: "96 / 31", objectFit: "cover", borderRadius: 2, display: "block" }}
            />
          </PanelSectionRow>
        )}
        <PanelSectionRow>
          <Field label="Playtime" bottomSeparator="standard">
            <span style={{ fontVariantNumeric: "tabular-nums" }}>
              {formatPlaytime(game.playTimeInMilliseconds)}
            </span>
          </Field>
        </PanelSectionRow>
        <PanelSectionRow>
          <Field label="Last played" bottomSeparator="none">
            {running ? "Now" : formatDay(game.lastTimePlayed) || "Never"}
          </Field>
        </PanelSectionRow>
      </PanelSection>

      {folderNeeded && <SaveFolderNeeded game={game} running={running} files={files} />}

      {!folderNeeded && <PanelSection title="Cloud save">
        {!line && (
          <PanelSectionRow>
            <Field label="Checking…" bottomSeparator="none" />
          </PanelSectionRow>
        )}
        {line && (
          <PanelSectionRow>
            <Field
              label={<span style={{ color: line.attention ? ATTENTION : undefined }}>{line.label}</span>}
              description={failure ?? line.detail}
              bottomSeparator={cloud?.available ? "standard" : "none"}
            />
          </PanelSectionRow>
        )}
        {cloud?.available && cloud.state === "conflict" && (
          <>
            <PanelSectionRow>
              <ButtonItem layout="below" disabled={busy || running} onClick={() => run("keep_local_save", () => resolveCloud(gameKey, "local"), "upload")}>
                Keep this device's save
              </ButtonItem>
            </PanelSectionRow>
            <PanelSectionRow>
              <ButtonItem layout="below" disabled={busy || running} onClick={() => run("keep_cloud_save", () => resolveCloud(gameKey, "cloud"), "restore")}>
                Keep the cloud save
              </ButtonItem>
            </PanelSectionRow>
          </>
        )}
        {cloud?.available && cloud.state !== "conflict" && (
          <PanelSectionRow>
            <ButtonItem
              layout="below"
              disabled={busy || running}
              description={running ? "Quit the game to sync" : undefined}
              onClick={() => run("sync_now", () => syncCloud(gameKey), syncKind(cloud.state))}
            >
              {busy ? "Syncing…" : "Sync now"}
            </ButtonItem>
          </PanelSectionRow>
        )}
        {cloud?.available && (
          <PanelSectionRow>
            <ToggleField
              label="Sync automatically"
              description="Restores before you play, uploads when you quit"
              checked={cloud.automatic ?? false}
              disabled={busy}
              bottomSeparator="none"
              onChange={(on) =>
                run(on ? "automatic_sync_on" : "automatic_sync_off", () => setCloudAutomatic(gameKey, on))
              }
            />
          </PanelSectionRow>
        )}
      </PanelSection>}

      {!folderNeeded && cloud?.available && <SaveFolders game={game} running={running} />}
    </Focusable>
  );
}
