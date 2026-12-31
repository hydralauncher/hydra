// The centered dialogs of a non-Steam game: the one that adds a running one
// to the library, and the one that fixes its name afterwards. Both have a
// title the player can change, and IGDB's games with titles like it.

import {
  ConfirmModal,
  Field,
  gamepadDialogClasses,
  showModal,
  TextField,
  ToggleField,
} from "@decky/ui";
import { useEffect, useRef, useState } from "react";
import {
  addCatalogue,
  addCustom,
  getCatalogueMatch,
  getIgdbTitles,
  renameGame,
  type CatalogueMatch,
  type Game,
  type IgdbTitle,
} from "../backend";
import { failureText, titleOf } from "../format";
import { notify, shortcutAdded } from "../sessions";
import { renameShortcut } from "../steam";
import { useStore, type PendingShortcut } from "../store";
import { click, useDialogUsage } from "../usage";

/** Two-line rows: four fit the Deck's screen with the buttons in view. */
const SUGGESTIONS = 4;
const SEARCH_DELAY_MS = 350;

const FAILURES: Record<string, string> = {
  duplicate: "This game is already in your library.",
  launcher_running: "Close Hydra on the desktop, then try again.",
  offline: "No connection. Try again later.",
};

function Check() {
  return (
    <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M5 12.5l4.5 4.5L19 7.5" />
    </svg>
  );
}

/** IGDB's cover at the left of a suggestion; an empty tile keeps the titles aligned when it has none. */
function Cover({ url }: { url: string | null }) {
  const box = { width: 36, height: 48, borderRadius: 2, flex: "none" as const };
  return url ? (
    <img src={url} alt="" style={{ ...box, objectFit: "cover", display: "block" }} />
  ) : (
    <div style={{ ...box, background: "rgba(255, 255, 255, 0.06)" }} />
  );
}

/** Steam's icon slot lines up with the title only, so cover, title and description share one label. */
function SuggestionLabel({ game }: { game: IgdbTitle }) {
  const line = [game.publisher, game.releaseYear].filter(Boolean).join(" · ");
  return (
    <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
      <Cover url={game.coverImageUrl} />
      <div style={{ minWidth: 0 }}>
        <div>{game.title}</div>
        {line ? <div className={gamepadDialogClasses.FieldDescription}>{line}</div> : null}
      </div>
    </div>
  );
}

function origin(pending: PendingShortcut): string | undefined {
  const { source, from } = pending.info;
  if (source === "folder") return `From its folder name, ${from}`;
  if (source === "file") return `From its file name, ${from}`;
  if (source === "steam") return "From its name in Steam";
  return undefined;
}

/** IGDB's titles for what the player typed, a moment after they stop typing. */
function useSuggestions(query: string): IgdbTitle[] {
  const [titles, setTitles] = useState<IgdbTitle[]>([]);
  const asked = useRef(0);
  useEffect(() => {
    const ask = ++asked.current;
    const timer = window.setTimeout(async () => {
      const answer = await getIgdbTitles(query);
      if (ask !== asked.current) return;
      setTitles(answer.ok ? answer.data.slice(0, SUGGESTIONS) : []);
    }, SEARCH_DELAY_MS);
    return () => window.clearTimeout(timer);
  }, [query]);
  return titles;
}

/** The games the title may be, the picked one ticked. `none`: a row for "it is none of them". */
function Suggestions({
  titles,
  ticked,
  onPick,
  none,
}: {
  titles: IgdbTitle[];
  ticked: number | null;
  onPick: (game: IgdbTitle) => void;
  none?: { ticked: boolean; onPick: () => void };
}) {
  if (titles.length === 0 && !none) return null;
  const mark = (on: boolean) =>
    on ? (
      // As tall as the cover, so the mark sits on the row's middle.
      <span style={{ display: "flex", alignItems: "center", height: 48, color: "#fff" }}>
        <Check />
      </span>
    ) : null;
  return (
    <>
      <div className="DialogLabel" style={{ marginTop: 16, marginBottom: 4 }}>
        Is it one of these?
      </div>
      <div>
        {/* the row for none takes the place of the last one: the buttons stay in view */}
        {(none ? titles.slice(0, SUGGESTIONS - 1) : titles).map((game) => (
          <Field
            key={game.id}
            label={<SuggestionLabel game={game} />}
            focusable
            highlightOnFocus
            bottomSeparator="standard"
            padding="compact"
            onActivate={() => onPick(game)}
          >
            {mark(ticked === game.id)}
          </Field>
        ))}
        {none && (
          <Field
            label={
              <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
                <Cover url={null} />
                <div style={{ minWidth: 0 }}>
                  <div>None of these</div>
                  <div className={gamepadDialogClasses.FieldDescription}>Keep the title as typed, without a match</div>
                </div>
              </div>
            }
            focusable
            highlightOnFocus
            bottomSeparator="standard"
            padding="compact"
            onActivate={none.onPick}
          >
            {mark(none.ticked)}
          </Field>
        )}
      </div>
    </>
  );
}

function AddGameModal({ closeModal, pending }: { closeModal?: () => void; pending: PendingShortcut }) {
  const initial = pending.info.title ?? pending.name;
  const [title, setTitle] = useState(initial);
  const [query, setQuery] = useState(initial);
  const [ticked, setTicked] = useState<IgdbTitle | null>(null);
  const [rename, setRename] = useState(true);
  const [catalogue, setCatalogue] = useState<CatalogueMatch | null>(null);
  const titles = useSuggestions(query);
  const confirmed = useDialogUsage("add_game");

  // the dialog is gone, however it closed
  useEffect(() => () => void open.delete(pending.shortcutId), [pending.shortcutId]);

  // A picked game the catalogue has is added from there.
  useEffect(() => {
    setCatalogue(null);
    if (!ticked) return;
    let alive = true;
    void getCatalogueMatch(ticked.title).then((answer) => {
      if (alive && answer.ok) setCatalogue(answer.data);
    });
    return () => {
      alive = false;
    };
  }, [ticked]);

  const name = title.trim();
  const fromCatalogue = !!(ticked && catalogue);
  const renames = !fromCatalogue && rename && name !== pending.name;

  // The dialog closes at once. Until the game is added the panel says so and
  // has no button: the one that opened this dialog would open it again.
  const add = async () => {
    const { setAdding } = useStore.getState();
    setAdding(pending.shortcutId, true);
    const call = fromCatalogue
      ? addCatalogue(pending.shortcutId, pending.executable, pending.startedAt, catalogue!.objectId, catalogue!.title)
      : addCustom(pending.shortcutId, pending.executable, pending.startedAt, name, ticked?.id ?? null);
    // a call that throws must not leave the panel without its button
    const answer = await call.catch(() => null).finally(() => setAdding(pending.shortcutId, false));
    if (!answer?.ok) {
      notify("add_failed", (answer && FAILURES[answer.error]) ?? "Couldn't add the game.");
      return;
    }
    if (renames) renameShortcut(pending.shortcutId, name);
    shortcutAdded(pending, answer.data, false);
  };

  return (
    <ConfirmModal
      strTitle="Add to Hydra"
      strOKButtonText={fromCatalogue ? `Add ${catalogue!.title}` : "Add game"}
      strCancelButtonText="Cancel"
      bOKDisabled={!name}
      closeModal={closeModal}
      onOK={() => {
        confirmed();
        void add();
      }}
      strDescription={
        <div style={{ display: "flex", flexDirection: "column" }}>
          <div style={{ marginBottom: 12 }}>
            {pending.info.hasCloud
              ? "Hydra Cloud keeps its title, artwork, playtime and saves in your account."
              : "Hydra counts its playtime on this device."}{" "}
            You can change the name later on the game's page.
          </div>
          <TextField
            label="Title"
            value={title}
            spellCheck={false}
            description={title === initial && !ticked ? origin(pending) : undefined}
            onChange={(event) => {
              setTitle(event.target.value);
              setQuery(event.target.value);
              setTicked(null);
            }}
          />
          {fromCatalogue ? (
            <Field
              label={`${catalogue!.title} is in the catalogue`}
              description="Hydra adds it from there, with achievements and automatic save locations."
              bottomSeparator="none"
            />
          ) : name !== pending.name ? (
            <ToggleField
              label="Use this title in Steam"
              description={`Renames the shortcut ${pending.name}`}
              checked={rename}
              onChange={(on) => {
                click(on ? "rename_on" : "rename_off");
                setRename(on);
              }}
              bottomSeparator="none"
            />
          ) : null}
          <Suggestions
            titles={titles}
            ticked={ticked?.id ?? null}
            onPick={(game) => {
              const off = ticked?.id === game.id;
              click(off ? "suggestion_cleared" : "suggestion_picked");
              setTicked(off ? null : game);
              if (!off) setTitle(game.title);
            }}
          />
        </div>
      }
    />
  );
}

/** The shortcuts whose add dialog is open. */
const open = new Set<string>();

export function openAddGame(pending: PendingShortcut) {
  // one dialog per game, and none while the game is being added
  if (open.has(pending.shortcutId) || useStore.getState().adding[pending.shortcutId]) return;
  open.add(pending.shortcutId);
  showModal(<AddGameModal pending={pending} />);
}

/** IGDB's id for "none of IGDB's games". */
const NO_MATCH = 0;

/** The Steam shortcut of a game, when this session knows it. */
function shortcutOf(key: string): string | null {
  const { shortcuts } = useStore.getState();
  return Object.keys(shortcuts).find((id) => shortcuts[id] === key) ?? null;
}

function RenameGameModal({ closeModal, game }: { closeModal?: () => void; game: Game }) {
  const initial = titleOf(game);
  const [title, setTitle] = useState(initial);
  const [query, setQuery] = useState(initial);
  // `null`: as it was
  const [match, setMatch] = useState<number | null>(null);
  const [inSteam, setInSteam] = useState(true);
  const titles = useSuggestions(query);
  const confirmed = useDialogUsage("rename_game");
  const shortcut = shortcutOf(game.key);

  const name = title.trim();
  const ticked = match ?? game.igdbId ?? null;
  const changed = name !== initial || (match !== null && match !== (game.igdbId ?? null));

  const save = async () => {
    const answer = await renameGame(game.key, name, match).catch(() => null);
    if (!answer?.ok) {
      notify("rename_failed", failureText(answer?.error ?? "unknown"), game);
      return;
    }
    // the running flag is the panel's own
    const running = !!useStore.getState().sessions[game.key];
    useStore.getState().updateGame({ ...answer.data, running });
    if (shortcut && inSteam && name !== initial) renameShortcut(shortcut, name);
  };

  return (
    <ConfirmModal
      strTitle="Name and artwork"
      strOKButtonText="Save"
      strCancelButtonText="Cancel"
      bOKDisabled={!name || !changed}
      closeModal={closeModal}
      onOK={() => {
        confirmed();
        void save();
      }}
      strDescription={
        <div style={{ display: "flex", flexDirection: "column" }}>
          <div style={{ marginBottom: 12 }}>Changes the game in your Hydra library. Playtime and saves stay.</div>
          <TextField
            label="Title"
            value={title}
            spellCheck={false}
            onChange={(event) => {
              setTitle(event.target.value);
              setQuery(event.target.value);
              // the pick was for the title before
              setMatch(null);
            }}
          />
          {shortcut && name !== initial ? (
            <ToggleField
              label="Use this title in Steam"
              description="Renames the shortcut too"
              checked={inSteam}
              onChange={(on) => {
                click(on ? "rename_on" : "rename_off");
                setInSteam(on);
              }}
              bottomSeparator="none"
            />
          ) : null}
          <Suggestions
            titles={titles}
            ticked={ticked}
            onPick={(picked) => {
              click("suggestion_picked");
              setMatch(picked.id);
              setTitle(picked.title);
            }}
            none={{
              ticked: ticked === NO_MATCH,
              onPick: () => {
                click("no_match");
                setMatch(NO_MATCH);
              },
            }}
          />
        </div>
      }
    />
  );
}

export function openRenameGame(game: Game) {
  showModal(<RenameGameModal game={game} />);
}
