// The save location picker: the places games keep their saves in instead of
// a raw path, the files the last session changed first, and one dialog for a
// file or a whole folder.

import { DialogButton, Focusable, ModalRoot, showModal, Spinner } from "@decky/ui";
import { useEffect, useRef, useState } from "react";
import {
  browse,
  getSessionFiles,
  type Browse,
  type BrowseEntry,
  type BrowsePlace,
  type Game,
  type SessionFile,
} from "../backend";
import { failureText, formatSize, formatWhen, titleOf } from "../format";
import { useStore } from "../store";
import { click, useDialogUsage } from "../usage";
import { Icon, MUTED, type IconName } from "./ui";

export type Kind = "dir" | "file";

export interface Picked {
  path: string;
  kind: Kind;
}

const CSS = `
/* Steam's dialogs are 660 px wide: two columns need more */
.DialogContent:has(.hydra-picker) { width: 952px; max-width: calc(100vw - 96px); }
.hydra-picker-places > :first-child .hydra-picker-label, .hydra-picker-places > .hydra-picker-label:first-child { margin-top: 0; }
.hydra-picker-item { flex: none; display: flex; align-items: center; gap: 12px; min-height: 40px; padding: 0 12px; background: rgba(255, 255, 255, 0.06); font-size: 15px; color: #fff; }
.hydra-picker-item.hydra-plain { color: rgba(255, 255, 255, 0.4); background: rgba(255, 255, 255, 0.03); }
.hydra-picker-item .hydra-meta { margin-left: auto; font-size: 12px; color: ${MUTED}; font-variant-numeric: tabular-nums; white-space: nowrap; }
.hydra-picker-item.hydra-plain .hydra-meta { color: rgba(255, 255, 255, 0.3); }
.hydra-picker-item.hydra-focus { background: #fff; color: #23262e; }
.hydra-picker-item.hydra-focus .hydra-meta, .hydra-picker-item.hydra-focus .hydra-why { color: #23262e; }
.hydra-picker-place { display: flex; align-items: center; gap: 10px; height: 36px; padding: 0 10px; border-radius: 2px; font-size: 15px; color: #dcdedf; }
.hydra-picker-place.hydra-on { background: rgba(255, 255, 255, 0.15); color: #fff; }
.hydra-picker-place.hydra-focus { background: #fff; color: #23262e; }
.hydra-picker-label { margin: 16px 0 4px; font-size: 12px; line-height: 16px; font-weight: 600; letter-spacing: 0.6px; text-transform: uppercase; color: rgba(255, 255, 255, 0.6); }
`;

const GROUPS: [BrowsePlace["group"], string, IconName][] = [
  ["game", "This game", "game"],
  ["windows", "Windows folders of the game", "windows"],
  ["device", "This device", "home"],
];

/** The entries one "Show more" adds. */
const MORE = 400;

/** The list on the right is a folder, or the files the last session changed. */
type View = { kind: "folder"; path: string | null } | { kind: "changed" };

function Picker({
  game,
  only,
  done,
  closeModal,
}: {
  game: Game;
  /** A location that changes keeps its kind. */
  only?: Kind;
  done: (picked: Picked | null) => void;
  closeModal?: () => void;
}) {
  const stored = useStore((state) => state.sessionFiles[game.key]);
  const [fetched, setFetched] = useState<SessionFile[] | null>(null);
  const [loading, setLoading] = useState(true);
  const [view, setView] = useState<View>({ kind: "folder", path: null });
  const [data, setData] = useState<Browse | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const asked = useRef(0);
  // how many entries to ask for: more than the backend's first page once the player asks
  const [listed, setListed] = useState<number | null>(null);
  const confirmed = useDialogUsage("save_picker");

  const folder = view.kind === "folder" ? view.path : undefined;
  useEffect(() => {
    if (folder === undefined) return;
    const ask = ++asked.current;
    setLoading(true);
    void browse(game.key, folder, listed)
      .then((answer) => {
        if (ask !== asked.current) return;
        if (answer.ok) {
          setData(answer.data);
          setFailure(null);
        } else {
          setFailure(answer.error === "unreadable" ? "Hydra can't read that folder." : failureText(answer.error));
        }
      })
      .catch(() => {
        if (ask === asked.current) setFailure(failureText("unknown"));
      })
      .finally(() => {
        if (ask === asked.current) setLoading(false);
      });
  }, [game.key, folder, listed]);

  // After the first listing: the backend runs one command at a time. The
  // store's copy can be of an older session, so the picker asks again.
  useEffect(() => {
    if (only === "dir") return;
    let alive = true;
    void getSessionFiles(game.key)
      .then((answer) => {
        if (alive && answer.ok) setFetched(answer.data);
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [game.key, only]);

  const choose = (picked: Picked, button: "picker_use_file" | "picker_use_folder") => {
    click(button);
    confirmed();
    done(picked);
    closeModal?.();
  };
  const cancel = () => {
    done(null);
    closeModal?.();
  };
  const showMore = () => {
    click("picker_show_more");
    setListed((data?.entries.length ?? 0) + MORE);
  };
  const showChanged = () => {
    click("picker_place");
    setView({ kind: "changed" });
  };
  const open = (path: string, button: "picker_place" | "picker_open_folder" | "picker_up") => {
    click(button);
    setListed(null);
    setView({ kind: "folder", path });
  };

  // only what the wanted kind can be
  const offered = only === "dir" ? [] : (fetched ?? stored ?? []);
  // a location that stays a file takes the file itself, never its folder
  const pickOf = (file: SessionFile): Picked =>
    only === "file" ? { path: file.path, kind: "file" } : { path: file.pick.path, kind: file.pick.kind };
  const places = data?.places ?? [];
  const here = view.kind === "folder" ? data : null;
  const inPlace = (place: BrowsePlace) =>
    !!here && (here.path === place.path || here.path.startsWith(`${place.path}/`));
  // the most precise place the folder is in
  const current = places.filter(inPlace).sort((a, b) => b.path.length - a.path.length)[0];

  const meta = (size: number | null, at: string | null) =>
    [size === null ? null : formatSize(size), formatWhen(at)].filter(Boolean).join(" · ");

  const entry = (item: BrowseEntry) => {
    const isFolder = item.kind === "dir";
    const usable = isFolder || only !== "dir";
    const press = isFolder
      ? () => open(item.path, "picker_open_folder")
      : () => choose({ path: item.path, kind: "file" }, "picker_use_file");
    const body = (
      <>
        <Icon name={isFolder ? "folder" : "file"} />
        <span className="hydra-ell">{item.name}</span>
        {item.changed && (
          <span className="hydra-why" style={{ display: "flex", alignItems: "center", gap: 5, fontSize: 12, flex: "none" }}>
            <Icon name="clock" size={14} />
            Changed in your last session
          </span>
        )}
        <span className="hydra-meta">{meta(item.sizeBytes, item.modifiedAt)}</span>
      </>
    );
    const className = `hydra-picker-item${item.plain || !usable ? " hydra-plain" : ""}`;
    if (!usable) {
      return (
        <div key={item.path} className={className}>
          {body}
        </div>
      );
    }
    return (
      <Focusable
        key={item.path}
        className={className}
        focusClassName="hydra-focus"
        noFocusRing
        onActivate={press}
        onClick={press}
        onOKActionDescription={isFolder ? "Open" : "Back up this file"}
      >
        {body}
      </Focusable>
    );
  };

  return (
    <ModalRoot closeModal={cancel} onCancel={cancel} bAllowFullSize>
      <style>{CSS}</style>
      <div className="hydra-picker">
        <div style={{ fontSize: 22, lineHeight: "28px", fontWeight: 700, color: "#fff" }}>Save location</div>
        <div style={{ marginTop: 6, fontSize: 14, lineHeight: "20px", color: MUTED }}>
          {titleOf(game)} ·{" "}
          {only === "file"
            ? "choose the file where the game keeps its save."
            : only === "dir"
              ? "choose the folder where the game keeps its saves."
              : "choose the folder or the file where the game keeps its saves."}
        </div>
        <Focusable
          flow-children="row"
          style={{ display: "grid", gridTemplateColumns: "232px minmax(0, 1fr)", gap: 24, marginTop: 20 }}
        >
          <Focusable className="hydra-picker-places" style={{ display: "flex", flexDirection: "column" }}>
            {offered.length > 0 && (
              <>
                <div className="hydra-picker-label">Suggested</div>
                <Focusable
                  className={`hydra-picker-place${view.kind === "changed" ? " hydra-on" : ""}`}
                  focusClassName="hydra-focus"
                  noFocusRing
                  onActivate={showChanged}
                  onClick={showChanged}
                >
                  <Icon name="clock" />
                  <span className="hydra-ell">Changed last session</span>
                  <span style={{ marginLeft: "auto", fontSize: 12, fontVariantNumeric: "tabular-nums" }}>
                    {offered.length}
                  </span>
                </Focusable>
              </>
            )}
            {GROUPS.map(([group, label, icon]) => {
              const inGroup = places.filter((place) => place.group === group);
              if (inGroup.length === 0) return null;
              return (
                <div key={group} style={{ display: "flex", flexDirection: "column" }}>
                  <div className="hydra-picker-label">{label}</div>
                  {inGroup.map((place) => (
                    <Focusable
                      key={place.path}
                      className={`hydra-picker-place${current === place ? " hydra-on" : ""}`}
                      focusClassName="hydra-focus"
                      noFocusRing
                      onActivate={() => open(place.path, "picker_place")}
                      onClick={() => open(place.path, "picker_place")}
                    >
                      <Icon name={icon} />
                      <span className="hydra-ell">{place.label}</span>
                    </Focusable>
                  ))}
                </div>
              );
            })}
          </Focusable>

          <Focusable style={{ display: "flex", flexDirection: "column", minWidth: 0 }}>
            <div
              style={{
                display: "flex",
                alignItems: "center",
                gap: 8,
                height: 40,
                paddingRight: 12,
                background: "rgba(255, 255, 255, 0.06)",
                fontSize: 15,
                color: MUTED,
              }}
            >
              {here?.parent ? (
                <Focusable
                  className="hydra-picker-item"
                  focusClassName="hydra-focus"
                  noFocusRing
                  style={{ width: 40, height: 40, padding: 0, justifyContent: "center", background: "rgba(255, 255, 255, 0.1)" }}
                  onActivate={() => open(here.parent!, "picker_up")}
                  onClick={() => open(here.parent!, "picker_up")}
                  onOKActionDescription="Up one folder"
                >
                  <Icon name="arrowUp" />
                </Focusable>
              ) : (
                <div style={{ width: 12 }} />
              )}
              <span className="hydra-ell">
                {view.kind === "changed"
                  ? "Changed last session"
                  : (here?.trail ?? []).map((part, index, all) => (
                      <span key={index} style={index === all.length - 1 ? { color: "#fff", fontWeight: 600 } : undefined}>
                        {index > 0 && <span style={{ margin: "0 8px" }}>›</span>}
                        {part}
                      </span>
                    ))}
              </span>
              {here && (
                <span
                  className="hydra-ell"
                  style={{ marginLeft: "auto", paddingLeft: 12, fontSize: 12, color: "rgba(255, 255, 255, 0.45)", flex: "0 1 auto" }}
                >
                  {here.shown}
                </span>
              )}
            </div>
            <Focusable
              style={{
                marginTop: 8,
                display: "flex",
                flexDirection: "column",
                gap: 2,
                height: 380,
                overflowY: "auto",
              }}
            >
              {failure && <div style={{ padding: 12, color: MUTED }}>{failure}</div>}
              {!failure && view.kind === "folder" && !here && (
                <div style={{ display: "flex", justifyContent: "center", padding: 24 }}>
                  <Spinner style={{ width: 24, height: 24 }} />
                </div>
              )}
              {!failure && here && here.entries.length === 0 && (
                <div style={{ padding: 12, color: MUTED }}>This folder is empty.</div>
              )}
              {!failure && here?.entries.map(entry)}
              {!failure && here?.more && (
                <Focusable
                  className="hydra-picker-item"
                  focusClassName="hydra-focus"
                  noFocusRing
                  onActivate={showMore}
                  onClick={showMore}
                  onOKActionDescription="Show more"
                >
                  <Icon name="folder" />
                  <span className="hydra-ell">Show more of this folder</span>
                </Focusable>
              )}
              {view.kind === "changed" &&
                offered.map((file) => {
                  const pick = pickOf(file);
                  const press = () => choose(pick, "picker_use_file");
                  return (
                    <Focusable
                      key={file.path}
                      className="hydra-picker-item"
                      focusClassName="hydra-focus"
                      noFocusRing
                      onActivate={press}
                      onClick={press}
                      onOKActionDescription={pick.kind === "file" ? "Back up this file" : "Back up its folder"}
                    >
                      <Icon name="file" />
                      <span className="hydra-ell">{file.name}</span>
                      <span className="hydra-meta">
                        {[file.where, meta(file.sizeBytes, file.modifiedAt)].filter(Boolean).join(" · ")}
                      </span>
                    </Focusable>
                  );
                })}
            </Focusable>
          </Focusable>
        </Focusable>
        <Focusable flow-children="row" style={{ display: "flex", alignItems: "center", gap: 12, marginTop: 24 }}>
          <div className="hydra-ell" style={{ flex: 1, fontSize: 14, color: MUTED }}>
            {only === "dir"
              ? "Open the folder with the saves, then use it."
              : only === "file"
                ? "Pick the save file."
                : "Pick a file to back it up alone, or use the whole folder."}
          </div>
          {only !== "file" && here && (
            <DialogButton
              style={{ width: "auto", minWidth: 200 }}
              // the list is of the folder before, until the one asked for answers
              disabled={loading || !!failure}
              onClick={() => choose({ path: here.path, kind: "dir" }, "picker_use_folder")}
            >
              Use this folder
            </DialogButton>
          )}
          <DialogButton style={{ width: "auto", minWidth: 140 }} onClick={cancel}>
            Cancel
          </DialogButton>
        </Focusable>
      </div>
    </ModalRoot>
  );
}

/** The player picks a folder or a file of the game; `null` when they close the dialog. */
export function pickSaveLocation(game: Game, only?: Kind): Promise<Picked | null> {
  return new Promise((resolve) => {
    let settled = false;
    const done = (picked: Picked | null) => {
      if (settled) return;
      settled = true;
      if (!picked) click("picker_closed");
      resolve(picked);
    };
    showModal(<Picker game={game} only={only} done={done} />);
  });
}
