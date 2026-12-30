// The centered dialog that adds a running non-Steam game to the library: a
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
  type CatalogueMatch,
  type IgdbTitle,
} from "../backend";
import { notify, shortcutAdded } from "../sessions";
import { renameShortcut } from "../steam";
import type { PendingShortcut } from "../store";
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

function AddGameModal({ closeModal, pending }: { closeModal?: () => void; pending: PendingShortcut }) {
  const initial = pending.info.title ?? pending.name;
  const [title, setTitle] = useState(initial);
  const [query, setQuery] = useState(initial);
  const [ticked, setTicked] = useState<IgdbTitle | null>(null);
  const [rename, setRename] = useState(true);
  const [titles, setTitles] = useState<IgdbTitle[]>([]);
  const [catalogue, setCatalogue] = useState<CatalogueMatch | null>(null);
  const asked = useRef(0);
  const confirmed = useDialogUsage("add_game");

  // IGDB's titles for what the player typed (a pick fills the title without searching again).
  useEffect(() => {
    const ask = ++asked.current;
    const timer = window.setTimeout(async () => {
      const answer = await getIgdbTitles(query);
      if (ask !== asked.current) return;
      setTitles(answer.ok ? answer.data.slice(0, SUGGESTIONS) : []);
    }, SEARCH_DELAY_MS);
    return () => window.clearTimeout(timer);
  }, [query]);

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

  const add = async () => {
    const answer = fromCatalogue
      ? await addCatalogue(pending.shortcutId, pending.executable, pending.startedAt, catalogue!.objectId, catalogue!.title)
      : await addCustom(pending.shortcutId, pending.executable, pending.startedAt, name, ticked?.id ?? null);
    if (!answer.ok) {
      notify("add_failed", FAILURES[answer.error] ?? "Couldn't add the game.");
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
              : "Hydra counts its playtime on this device."}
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
          {titles.length > 0 && (
            <>
              <div className="DialogLabel" style={{ marginTop: 16, marginBottom: 4 }}>
                Suggestions from IGDB
              </div>
              <div>
                {titles.map((game) => (
                  <Field
                    key={game.id}
                    label={<SuggestionLabel game={game} />}
                    focusable
                    highlightOnFocus
                    bottomSeparator="standard"
                    padding="compact"
                    onActivate={() => {
                      const off = ticked?.id === game.id;
                      click(off ? "suggestion_cleared" : "suggestion_picked");
                      setTicked(off ? null : game);
                      if (!off) setTitle(game.title);
                    }}
                  >
                    {ticked?.id === game.id ? (
                      // As tall as the cover, so the mark sits on the row's middle.
                      <span style={{ display: "flex", alignItems: "center", height: 48, color: "#fff" }}>
                        <Check />
                      </span>
                    ) : null}
                  </Field>
                ))}
              </div>
            </>
          )}
        </div>
      }
    />
  );
}

export function openAddGame(pending: PendingShortcut) {
  showModal(<AddGameModal pending={pending} />);
}
