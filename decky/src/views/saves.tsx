// A game's save folders: the ones Hydra found, the ones the player chose,
// and for a custom game without one, the files its last session wrote.

import { FileSelectionType, openFilePicker } from "@decky/api";
import {
  ButtonItem,
  ConfirmModal,
  Field,
  Menu,
  MenuItem,
  PanelSection,
  PanelSectionRow,
  showContextMenu,
  showModal,
} from "@decky/ui";
import { useState, type ReactNode } from "react";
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
import { LOCALE, failureText } from "../format";
import { useStore } from "../store";
import { click, useDialogUsage } from "../usage";
import { ATTENTION } from "./rows";

const MUTED = "#b8bcbf";

const FAILURES: Record<string, string> = {
  cloud_save_custom_path_empty: "Nothing to back up there.",
  cloud_save_custom_path_overlap: "Hydra already backs up part of that location.",
  cloud_save_custom_path_overlaps_existing: "Hydra already backs up part of that location.",
  cloud_save_custom_path_unreadable: "Hydra can't read that location.",
  launcher_running: "Close Hydra on the desktop, then try again.",
  offline: "No connection. Try again later.",
  game_running: "Quit the game first.",
};

type Kind = "dir" | "file";

function knownFailure(code: string): string | null {
  if (FAILURES[code]) return FAILURES[code];
  if (code.includes("overlap")) return "Hydra already backs up part of that location.";
  return null;
}

function failureOf(answer: { error: string }): string {
  return knownFailure(answer.error) ?? failureText(answer.error);
}

function FolderIcon() {
  return (
    <svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <path d="M2.5 6.2A1.7 1.7 0 0 1 4.2 4.5h5l2.1 2.3h8.5a1.7 1.7 0 0 1 1.7 1.7v10a1.7 1.7 0 0 1-1.7 1.7H4.2a1.7 1.7 0 0 1-1.7-1.7z" />
    </svg>
  );
}

function FileIcon() {
  return (
    <svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <path d="M6 2.5h8l5 5v12.3a1.7 1.7 0 0 1-1.7 1.7H6a1.7 1.7 0 0 1-1.7-1.7V4.2A1.7 1.7 0 0 1 6 2.5zm7.5 1.4V8h4.1z" />
    </svg>
  );
}

function Attention({ children }: { children: ReactNode }) {
  return <span style={{ color: ATTENTION }}>{children}</span>;
}

function LocationRow({
  kind,
  name,
  where,
  menu,
  pick,
  last,
}: {
  kind: "dir" | "file";
  name: string;
  where: string;
  menu?: () => void;
  pick?: () => void;
  last?: boolean;
}) {
  const press = pick ?? menu;
  return (
    <Field
      label={
        <div style={{ display: "flex", alignItems: "center", gap: 10, minWidth: 0 }}>
          <span style={{ display: "flex", color: MUTED, flexShrink: 0 }}>
            {kind === "file" ? <FileIcon /> : <FolderIcon />}
          </span>
          <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{name}</span>
        </div>
      }
      description={<div style={{ paddingLeft: 28 }}>{where}</div>}
      focusable={!!press}
      highlightOnFocus={!!press}
      onActivate={press}
      onOKActionDescription={pick ? "Back up this file" : undefined}
      onOptionsButton={menu}
      onOptionsActionDescription={menu ? "Change or remove" : undefined}
      bottomSeparator={last ? "none" : "standard"}
    />
  );
}

/** A folder or a file the player picks, starting where the game's saves usually are. */
async function pickLocation(
  saves: SaveLocations | undefined,
  game: Game,
  kind: Kind
): Promise<string | null> {
  const start =
    saves?.browseFrom ??
    game.executablePath?.replace(/[\\/][^\\/]*$/, "") ??
    "/home";
  const select = kind === "file" ? FileSelectionType.FILE : FileSelectionType.FOLDER;
  try {
    const picked = await openFilePicker(select, start, true, true);
    click("picker_picked");
    return picked.realpath || picked.path || null;
  } catch {
    // closed without a pick
    click("picker_closed");
    return null;
  }
}

/**
 * Folder or file: a custom game can back up a single file. A Steam game's
 * saves are folders.
 */
function chooseKind(game: Game, then: (kind: Kind) => void) {
  if (game.shop !== "custom") {
    then("dir");
    return;
  }
  showContextMenu(
    <Menu label="Back up" cancelText="Cancel" onCancel={() => click("menu_closed")}>
      <MenuItem
        onSelected={() => {
          click("back_up_folder");
          then("dir");
        }}
      >
        A folder
      </MenuItem>
      <MenuItem
        onSelected={() => {
          click("back_up_file");
          then("file");
        }}
      >
        A file
      </MenuItem>
    </Menu>
  );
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


function timeOf(iso: string): string {
  const date = new Date(iso);
  return Number.isNaN(date.getTime())
    ? ""
    : date.toLocaleTimeString(LOCALE, { hour: "numeric", minute: "2-digit" });
}

/**
 * The cloud save of a custom game with no save folder: Hydra can't find its
 * saves by itself, so the player picks what it wrote, or a folder.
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
  const saves = useStore((state) => state.saves[game.key]);
  const { busy, failure, run } = useSaveChange(game);
  const written = files ?? [];

  const choose = () => {
    click(written.length > 0 ? "choose_other_folder" : "choose_save_folder");
    chooseKind(game, async (kind) => {
      const path = await pickLocation(saves, game, kind);
      if (path) await run(() => addSaveLocation(game.key, path, kind), ADDED_NOT_UPLOADED);
    });
  };

  const detail = running
    ? "Hydra can't find the saves of a custom game by itself. Choose its folder after you quit."
    : written.length > 0
      ? "Hydra can't find the saves of a custom game by itself. Pick what it saved while you played, or choose its folder."
      : "Hydra can't find the saves of a custom game by itself. Choose its folder.";

  return (
    <>
      <PanelSection title="Cloud save">
        <PanelSectionRow>
          <Field
            label={<Attention>Save folder needed</Attention>}
            description={failure ?? detail}
            bottomSeparator="none"
          />
        </PanelSectionRow>
      </PanelSection>
      {!running && written.length > 0 && (
        <PanelSection title="Saved while you played">
          {written.map((file) => (
            <PanelSectionRow key={file.path}>
              <LocationRow
                kind="file"
                name={file.name}
                where={[file.where, timeOf(file.modifiedAt)].filter(Boolean).join(" · ")}
                pick={
                  busy
                    ? undefined
                    : () => {
                        click("pick_written_file");
                        void run(
                          () => addSaveLocation(game.key, file.pick.path, file.pick.kind),
                          ADDED_NOT_UPLOADED
                        );
                      }
                }
              />
            </PanelSectionRow>
          ))}
          <PanelSectionRow>
            <ButtonItem layout="below" disabled={busy} onClick={choose}>
              Choose another folder
            </ButtonItem>
          </PanelSectionRow>
        </PanelSection>
      )}
      {!running && written.length === 0 && (
        <PanelSection>
          <PanelSectionRow>
            <ButtonItem layout="below" disabled={busy} onClick={choose}>
              Choose save folder
            </ButtonItem>
          </PanelSectionRow>
        </PanelSection>
      )}
    </>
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

/** The save folders section of a game whose saves sync. */
export function SaveFolders({ game, running }: { game: Game; running: boolean }) {
  const saves = useStore((state) => state.saves[game.key]);
  const { busy, failure, run } = useSaveChange(game);
  if (!saves) return null;
  const locked = busy || running;

  const add = () => {
    click("add_save_folder");
    chooseKind(game, async (kind) => {
      const path = await pickLocation(saves, game, kind);
      if (path) await run(() => addSaveLocation(game.key, path, kind), ADDED_NOT_UPLOADED);
    });
  };

  // A location keeps its kind: a file moves to another file.
  const change = async (location: SaveLocation) => {
    click("change_location");
    const path = await pickLocation(saves, game, location.kind);
    if (path && location.rawPath) {
      await run(
        () => changeSaveLocation(game.key, location.rawPath!, path, location.kind),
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

  return (
    <PanelSection title="Save folders">
      {saves.locations.map((location) => (
        <PanelSectionRow key={location.rawPath ?? location.path}>
          <LocationRow
            kind={location.kind}
            name={location.name}
            where={whereOf(location)}
            menu={location.custom && !locked ? menu(location) : undefined}
          />
        </PanelSectionRow>
      ))}
      <PanelSectionRow>
        <ButtonItem
          layout="below"
          disabled={locked}
          description={
            failure ??
            (running
              ? "Quit the game to change its save folders."
              : game.shop === "steam"
                ? "Only if Hydra missed some of this game's saves."
                : undefined)
          }
          onClick={add}
        >
          Add save folder
        </ButtonItem>
      </PanelSectionRow>
    </PanelSection>
  );
}
