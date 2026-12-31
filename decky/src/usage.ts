// What the player does in the panel, for Hydra's usage data: which screens
// show, which buttons are pressed, which toasts appear. Only names from the
// lists below, never a game, a title or a folder. The launcher's "Share usage
// data" switches it off for the plugin too (crates/hydra-decky, usage.rs).

import { useEffect, useRef } from "react";
import { recordUsage } from "./backend";

export type Screen =
  | "loading"
  | "home"
  | "account"
  | "game"
  | "add_game"
  | "rename_game"
  | "save_picker"
  | "remove_location"
  /** The plugin can't work: the reason follows. */
  | "blocked_launcher_running"
  | "blocked_launcher_missing"
  | "blocked_signed_out"
  | "blocked_other"
  /** Steam's own page of a game with the Hydra button on it. */
  | "steam_game_page";

export type Button =
  // home
  | "account"
  | "recent_game"
  | "review_game"
  | "playing_game"
  | "add_to_hydra"
  | "add_as_new_game"
  | "link_game"
  // account
  | "get_cloud"
  | "renew_cloud"
  // game, account
  | "back"
  // game
  | "sync_now"
  | "keep_local_save"
  | "keep_cloud_save"
  | "automatic_sync_on"
  | "automatic_sync_off"
  | "name_and_artwork"
  | "no_match"
  // save folders
  | "choose_save_location"
  | "picker_place"
  | "picker_open_folder"
  | "picker_up"
  | "picker_show_more"
  | "picker_use_file"
  | "picker_use_folder"
  | "choose_other_folder"
  | "pick_written_file"
  | "add_save_folder"
  | "picker_picked"
  | "picker_closed"
  | "location_menu"
  | "menu_closed"
  | "change_location"
  | "remove_location"
  // dialogs
  | "suggestion_picked"
  | "suggestion_cleared"
  | "rename_on"
  | "rename_off"
  | "confirm"
  | "cancel"
  // blocked
  | "try_again"
  | "open_guide"
  // Steam's game page
  | "hydra_button";

export type Toast =
  | "game_added"
  | "session_counts"
  | "save_uploaded"
  | "save_restored"
  | "save_conflict"
  | "save_behind"
  | "choose_folder"
  | "close_launcher"
  | "add_failed"
  | "rename_failed"
  | "upload_failed";

export type UsageAction =
  | { kind: "screen"; name: Screen }
  | { kind: "left"; name: Screen; seconds: number }
  | { kind: "click"; screen: Screen; button: Button }
  | { kind: "toast"; name: Toast };

const MS_PER_SECOND = 1000;

/** The screens on show, a dialog above the panel last. */
const shown: { name: Screen; since: number }[] = [];
/** The last one that came on show: Decky's file picker closes the panel. */
let last: Screen = "home";

function record(action: UsageAction) {
  // usage data never gets in the way
  void recordUsage(action).catch(() => undefined);
}

/** A screen came on show. Returns what to call when it goes. */
export function showScreen(name: Screen): () => void {
  const entry = { name, since: Date.now() };
  shown.push(entry);
  last = name;
  record({ kind: "screen", name });
  return () => {
    const index = shown.indexOf(entry);
    if (index < 0) return;
    shown.splice(index, 1);
    // a dialog went: the screen below it is the one on show again
    last = shown[shown.length - 1]?.name ?? last;
    const seconds = Math.max(0, Math.round((Date.now() - entry.since) / MS_PER_SECOND));
    record({ kind: "left", name, seconds });
  };
}

/** Neither the panel nor a dialog of the plugin is on show. */
export function nothingShown(): boolean {
  return shown.length === 0;
}

/** A button was used, on the screen on show unless `on` names another. */
export function click(button: Button, on?: Screen) {
  record({ kind: "click", screen: on ?? shown[shown.length - 1]?.name ?? last, button });
}

/** A dialog on show, and how it ends. Returns what to call when it is confirmed. */
export function useDialogUsage(name: Screen): () => void {
  const confirmed = useRef(false);
  useEffect(() => {
    const leave = showScreen(name);
    return () => {
      if (!confirmed.current) click("cancel", name);
      leave();
    };
  }, [name]);
  return () => {
    confirmed.current = true;
    click("confirm", name);
  };
}

/** The Hydra button was drawn on a game's page in Steam. */
export function sawPlayBarButton() {
  record({ kind: "screen", name: "steam_game_page" });
}

export function toasted(name: Toast) {
  record({ kind: "toast", name });
}
