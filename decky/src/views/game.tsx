import { DialogButton, Focusable, PanelSection, PanelSectionRow, ToggleField } from "@decky/ui";
import { useEffect, useState } from "react";
import {
  getCloudStatus,
  resolveCloud,
  setCloudAutomatic,
  syncCloud,
  type Answer,
  type Cloud,
  type Game,
} from "../backend";
import { cloudLine, coverUrl, failureText, formatDay, formatPlaytime, formatWhen, headerUrls, titleOf } from "../format";
import { loadSaves } from "../sessions";
import { findGame, needsFolder, useStore, type SyncKind } from "../store";
import { click, type Button } from "../usage";
import { openRenameGame } from "./add-game";
import { cloudIcon } from "./rows";
import { SaveFolderNeeded, SaveFolders } from "./saves";
import { Art, Card, Icon, MUTED, Note, Opt, State, Styles, Tiles, type IconName } from "./ui";

function syncKind(state: Cloud["state"]): SyncKind {
  if (state === "local-ahead" || state === "untracked") return "upload";
  if (state === "remote-ahead") return "restore";
  return "sync";
}

/** What the sync button does, by where the save stands. */
function syncLabel(state: Cloud["state"]): { text: string; icon?: IconName } {
  if (state === "remote-ahead") return { text: "Restore cloud save", icon: "down" };
  if (state === "local-ahead" || state === "untracked") return { text: "Upload this save", icon: "up" };
  return { text: "Sync now" };
}

/** When each side's save was made, the newer one in white. */
function Sides({ cloud }: { cloud: Cloud }) {
  const device = formatWhen(cloud.localUpdatedAt);
  const remote = formatWhen(cloud.remoteUpdatedAt);
  if (!device && !remote) return null;
  const newer =
    cloud.state === "remote-ahead" ? "cloud" : cloud.state === "local-ahead" ? "device" : null;
  const side = (icon: IconName, label: string, when: string, bright: boolean) => (
    <div
      style={{
        display: "flex",
        alignItems: "center",
        gap: 8,
        fontSize: 13,
        lineHeight: "18px",
        color: bright ? "#fff" : MUTED,
      }}
    >
      <Icon name={icon} size={16} />
      <span style={{ whiteSpace: "nowrap" }}>{label}</span>
      <span
        style={{
          marginLeft: "auto",
          whiteSpace: "nowrap",
          fontVariantNumeric: "tabular-nums",
          fontWeight: bright ? 600 : undefined,
        }}
      >
        {when || "No save"}
      </span>
    </div>
  );
  return (
    <div style={{ padding: "2px 12px 10px", display: "flex", flexDirection: "column", gap: 6 }}>
      {side("deck", "This device", device, newer === "device")}
      {side("cloud", "Hydra Cloud", remote, newer === "cloud")}
    </div>
  );
}

/** A custom game's cover and name, and the way to change them. */
function CustomHead({ game, running }: { game: Game; running: boolean }) {
  return (
    <Card>
      <div style={{ display: "flex", alignItems: "center", gap: 12, padding: 12 }}>
        <Art urls={[coverUrl(game)]} style={{ width: 54, height: 72, borderRadius: 3 }} />
        <div style={{ minWidth: 0 }}>
          <div className="hydra-ell" style={{ fontSize: 17, lineHeight: "22px", fontWeight: 700, color: "#fff" }}>
            {titleOf(game)}
          </div>
          <div style={{ marginTop: 2, fontSize: 12, lineHeight: "16px", color: MUTED }}>Non-Steam game</div>
        </div>
      </div>
      <Opt
        icon="pencil"
        title="Name and artwork"
        sub={running ? "Quit the game to change them" : "Fix the title or the match"}
        onPress={
          running
            ? undefined
            : () => {
                click("name_and_artwork");
                openRenameGame(game);
              }
        }
      />
    </Card>
  );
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
      setFailure(failureText(answer.error));
    }
  };

  const sync = syncLabel(cloud?.state);
  const locked = busy || running;

  return (
    <Focusable
      onCancelButton={() => {
        click("back");
        setRoute({ name: "home" });
      }}
    >
      <Styles />
      <PanelSection>
        <PanelSectionRow>
          <div style={{ display: "flex", flexDirection: "column", gap: 8, paddingTop: 4 }}>
            {custom ? (
              <CustomHead game={game} running={running} />
            ) : (
              <Art urls={headerUrls(game)} style={{ width: "100%", aspectRatio: "460 / 215", borderRadius: 4 }} />
            )}
            <Tiles
              items={[
                ["Playtime", formatPlaytime(game.playTimeInMilliseconds)],
                ["Last played", running ? "Now" : formatDay(game.lastTimePlayed) || "Never"],
              ]}
            />
          </div>
        </PanelSectionRow>
      </PanelSection>

      {folderNeeded && <SaveFolderNeeded game={game} running={running} files={files} />}

      {!folderNeeded && (
        <PanelSection title="Cloud save">
          <PanelSectionRow>
            <Card>
              {!line && <State icon="cloud" label="Checking…" />}
              {line && (
                <State
                  icon={(cloud?.available ? cloudIcon(cloud) : null) ?? "off"}
                  label={line.label}
                  // the times of both saves stand right under it
                  detail={cloud?.available && cloud.state === "synced" ? "Both saves are the same" : line.detail}
                  attention={line.attention}
                />
              )}
              {cloud?.available && <Sides cloud={cloud} />}
              {failure && <Note>{failure}</Note>}
              {cloud?.available && cloud.state === "conflict" && (
                <div style={{ padding: "0 12px 12px", display: "flex", flexDirection: "column", gap: 8 }}>
                  <DialogButton
                    disabled={locked}
                    onClick={() => run("keep_local_save", () => resolveCloud(gameKey, "local"), "upload")}
                  >
                    Keep this device's save
                  </DialogButton>
                  <DialogButton
                    disabled={locked}
                    onClick={() => run("keep_cloud_save", () => resolveCloud(gameKey, "cloud"), "restore")}
                  >
                    Keep the cloud save
                  </DialogButton>
                </div>
              )}
              {cloud?.available && cloud.state !== "conflict" && (
                <div style={{ padding: "0 12px 12px" }}>
                  <DialogButton
                    disabled={locked}
                    onClick={() => run("sync_now", () => syncCloud(gameKey), syncKind(cloud.state))}
                  >
                    <span style={{ display: "flex", alignItems: "center", justifyContent: "center", gap: 8 }}>
                      {!busy && sync.icon && <Icon name={sync.icon} />}
                      {busy ? "Syncing…" : sync.text}
                    </span>
                  </DialogButton>
                  {running && (
                    <div style={{ marginTop: 8, fontSize: 12, lineHeight: "16px", color: MUTED }}>
                      Quit the game to sync
                    </div>
                  )}
                </div>
              )}
              {cloud?.available && (
                <div style={{ padding: "0 12px", borderTop: "1px solid rgba(255, 255, 255, 0.08)" }}>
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
                </div>
              )}
            </Card>
          </PanelSectionRow>
        </PanelSection>
      )}

      {!folderNeeded && cloud?.available && <SaveFolders game={game} running={running} />}
    </Focusable>
  );
}
