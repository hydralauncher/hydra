// A game's save folders: the ones Hydra found, the ones the player chose,
// and for a custom game without one, the files its last session wrote.

import {
  ConfirmModal,
  DialogButton,
  Menu,
  MenuItem,
  PanelSection,
  PanelSectionRow,
  showContextMenu,
  showModal,
} from "@decky/ui";
import { useState } from "react";
import {
  addSaveLocation,
  changeSaveLocation,
  removeSaveLocation,
  type Answer,
  type Game,
  type SaveLocation,
  type SaveLocations,
  type SessionFile,
} from "../backend";
import { notify } from "../sessions";
import { failureText, formatSize, formatWhen } from "../format";
import { useStore } from "../store";
import { click, useDialogUsage } from "../usage";
import { pickSaveLocation } from "./picker";
import { Card, Note, Opt, State } from "./ui";

const FAILURES: Record<string, string> = {
  cloud_save_custom_path_empty: "Nothing to back up there.",
  cloud_save_custom_path_overlap: "Hydra already backs up part of that location.",
  cloud_save_custom_path_overlaps_existing: "Hydra already backs up part of that location.",
  cloud_save_custom_path_unreadable: "Hydra can't read that location.",
  launcher_running: "Close Hydra on the desktop, then try again.",
  offline: "No connection. Try again later.",
  game_running: "Quit the game first.",
};

function knownFailure(code: string): string | null {
  if (FAILURES[code]) return FAILURES[code];
  if (code.includes("overlap")) return "Hydra already backs up part of that location.";
  return null;
}

function failureOf(answer: { error: string }): string {
  return knownFailure(answer.error) ?? failureText(answer.error);
}

const ADDED_NOT_UPLOADED = "Location added, but its upload failed.";
const MOVED_NOT_UPLOADED = "The upload failed, so the old location stays too.";

/**
 * Runs a change to the save folders and keeps its answer. A location is
 * kept even when its upload fails: the toast says so, since the view may
 * change with the new location.
 */
function useSaveChange(game: Game) {
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  const run = async (call: () => Promise<Answer<SaveLocations>>, uploadFailed = ADDED_NOT_UPLOADED) => {
    setBusy(true);
    setFailure(null);
    useStore.getState().setSyncing(game.key, "upload");
    const answer = await call();
    useStore.getState().setSyncing(game.key, null);
    setBusy(false);
    if (!answer.ok) {
      setFailure(failureOf(answer));
      return;
    }
    useStore.getState().setSaves(game.key, answer.data);
    const { syncError } = answer.data;
    if (syncError) {
      const reason = knownFailure(syncError);
      notify("upload_failed", reason ? `${uploadFailed} ${reason}` : uploadFailed, game);
    }
  };
  return { busy, failure, run };
}


/**
 * The cloud save of a custom game with no save location: Hydra can't find
 * its saves by itself, so the player picks what it wrote, or browses.
 */
export function SaveFolderNeeded({
  game,
  running,
  files,
}: {
  game: Game;
  running: boolean;
  files: SessionFile[] | undefined;
}) {
  const { busy, failure, run } = useSaveChange(game);
  const written = running ? [] : (files ?? []);

  const choose = async () => {
    click(written.length > 0 ? "choose_other_folder" : "choose_save_location");
    const picked = await pickSaveLocation(game);
    if (picked) await run(() => addSaveLocation(game.key, picked.path, picked.kind), ADDED_NOT_UPLOADED);
  };

  const detail = running
    ? "Choose it after you quit the game."
    : written.length > 0
      ? "Pick what the game saved while you played, or browse for it."
      : "Hydra can't find the saves of a non-Steam game by itself.";

  return (
    <PanelSection title="Cloud save">
      <PanelSectionRow>
        <Card>
          <State icon="warn" label="Save location needed" detail={detail} attention />
          {failure && <Note>{failure}</Note>}
          {written.map((file) => (
            <Opt
              key={file.path}
              icon="file"
              title={file.name}
              sub={[file.where, formatSize(file.sizeBytes), formatWhen(file.modifiedAt)].filter(Boolean).join(" · ")}
              okLabel="Back up this file"
              onPress={
                busy
                  ? undefined
                  : () => {
                      click("pick_written_file");
                      void run(() => addSaveLocation(game.key, file.pick.path, file.pick.kind), ADDED_NOT_UPLOADED);
                    }
              }
            />
          ))}
          {!running && (
            <div style={{ padding: 12, borderTop: written.length > 0 ? "1px solid rgba(255, 255, 255, 0.08)" : undefined }}>
              <DialogButton disabled={busy} onClick={() => void choose()}>
                {busy ? "Backing up…" : written.length > 0 ? "Browse for it" : "Choose save location"}
              </DialogButton>
            </div>
          )}
        </Card>
      </PanelSectionRow>
    </PanelSection>
  );
}

function whereOf(location: SaveLocation): string {
  if (!location.custom) return "Found by Hydra";
  return location.where ? `${location.where} · chosen by you` : "Chosen by you";
}

function RemoveLocationModal({
  location,
  onRemove,
  closeModal,
}: {
  location: SaveLocation;
  onRemove: () => void;
  closeModal?: () => void;
}) {
  const confirmed = useDialogUsage("remove_location");
  return (
    <ConfirmModal
      strTitle={`Stop backing up ${location.name}?`}
      strDescription={`Hydra stops tracking it on every device. The ${location.kind === "file" ? "file" : "folder"} itself stays where it is.`}
      strOKButtonText="Remove"
      strCancelButtonText="Cancel"
      bDestructiveWarning
      closeModal={closeModal}
      onOK={() => {
        confirmed();
        onRemove();
      }}
    />
  );
}

/** The save location section of a game whose saves sync. */
export function SaveFolders({ game, running }: { game: Game; running: boolean }) {
  const saves = useStore((state) => state.saves[game.key]);
  const { busy, failure, run } = useSaveChange(game);
  if (!saves) return null;
  const locked = busy || running;

  // A Steam game's saves are folders; a custom game can back up a single file.
  const add = async () => {
    click("add_save_folder");
    const picked = await pickSaveLocation(game, game.shop === "custom" ? undefined : "dir");
    if (picked) await run(() => addSaveLocation(game.key, picked.path, picked.kind), ADDED_NOT_UPLOADED);
  };

  // A location keeps its kind: a file moves to another file.
  const change = async (location: SaveLocation) => {
    click("change_location");
    const picked = await pickSaveLocation(game, location.kind);
    if (picked && location.rawPath) {
      await run(
        () => changeSaveLocation(game.key, location.rawPath!, picked.path, location.kind),
        MOVED_NOT_UPLOADED
      );
    }
  };

  const remove = (location: SaveLocation) => {
    click("remove_location");
    showModal(
      <RemoveLocationModal
        location={location}
        onRemove={() => {
          if (location.rawPath) void run(() => removeSaveLocation(game.key, location.rawPath!));
        }}
      />
    );
  };

  const menu = (location: SaveLocation) => () => {
    click("location_menu");
    showContextMenu(
      <Menu label={location.name} cancelText="Cancel" onCancel={() => click("menu_closed")}>
        <MenuItem onSelected={() => void change(location)}>Change location</MenuItem>
        <MenuItem tone="destructive" onSelected={() => remove(location)}>
          Remove
        </MenuItem>
      </Menu>
    );
  };

  const custom = game.shop === "custom";
  return (
    <PanelSection title={saves.locations.length === 1 ? "Save location" : "Save locations"}>
      <PanelSectionRow>
        <Card>
          {saves.locations.map((location) => (
            <Opt
              key={location.rawPath ?? location.path}
              icon={location.kind === "file" ? "file" : "folder"}
              title={location.name}
              sub={whereOf(location)}
              okLabel="Change or remove"
              onPress={location.custom && !locked ? menu(location) : undefined}
            />
          ))}
          {failure && (
            <div style={{ paddingTop: 12 }}>
              <Note>{failure}</Note>
            </div>
          )}
          <Opt
            title={custom ? "Add a folder or file" : "Add save folder"}
            sub={
              running
                ? "Quit the game to change its save locations"
                : busy
                  ? "Backing up…"
                  : custom
                    ? "If saves are in more places"
                    : "Only if Hydra missed some of this game's saves"
            }
            onPress={locked ? undefined : () => void add()}
          />
        </Card>
      </PanelSectionRow>
    </PanelSection>
  );
}
