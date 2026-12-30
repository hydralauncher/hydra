import { Field, Focusable, PanelSection, PanelSectionRow } from "@decky/ui";
import type { Game } from "../backend";
import { formatPlaytime, heroUrl, titleOf } from "../format";
import { useNow } from "../hooks";
import { needsFolder, playTimeNow, useStore, type RunningSession } from "../store";
import { click } from "../usage";
import { CloudStatus, GameRow } from "./rows";
import { PendingShortcutSection } from "./shortcut";

function formatTimer(milliseconds: number): string {
  const seconds = Math.floor(Math.max(0, milliseconds) / 1000);
  const pad = (value: number) => String(value).padStart(2, "0");
  const hours = Math.floor(seconds / 3600);
  const rest = `${pad(Math.floor((seconds % 3600) / 60))}:${pad(seconds % 60)}`;
  return hours > 0 ? `${hours}:${rest}` : rest;
}

function Playing({ game, session }: { game: Game; session: RunningSession }) {
  const now = useNow();
  const elapsed = now - session.startedAt;
  const open = () => {
    click("playing_game");
    useStore.getState().setRoute({ name: "game", key: game.key });
  };
  const hero = heroUrl(game);
  return (
    <PanelSectionRow>
      <Focusable
        onActivate={open}
        onClick={open}
        style={{ display: "flex", flexDirection: "column", gap: 8, padding: "4px 0 8px" }}
      >
        {hero && (
          <img
            src={hero}
            alt=""
            style={{ width: "100%", aspectRatio: "96 / 31", objectFit: "cover", borderRadius: 2, display: "block" }}
          />
        )}
        <div style={{ display: "flex", alignItems: "baseline", justifyContent: "space-between", gap: 8 }}>
          <span
            style={{
              fontSize: 16,
              lineHeight: "20px",
              color: "#dcdedf",
              overflow: "hidden",
              textOverflow: "ellipsis",
              whiteSpace: "nowrap",
            }}
          >
            {titleOf(game)}
          </span>
          <span style={{ fontSize: 16, lineHeight: "20px", color: "#fff", fontVariantNumeric: "tabular-nums" }}>
            {formatTimer(elapsed)}
          </span>
        </div>
        <div style={{ fontSize: 12, lineHeight: "16px", color: "#b8bcbf" }}>
          {formatPlaytime(playTimeNow(session, now))} played
        </div>
        <CloudStatus cloud={game.cloud} />
      </Focusable>
    </PanelSectionRow>
  );
}

export function Home() {
  const recents = useStore((state) => state.recents);
  const sessions = useStore((state) => state.sessions);
  const pending = useStore((state) => state.pending);
  const setRoute = useStore((state) => state.setRoute);
  const pageGames = useStore((state) => state.pageGames);
  const saves = useStore((state) => state.saves);
  const asksFolder = (key: string) => needsFolder({ recents, pageGames, saves }, key);

  const playing = recents.filter((game) => sessions[game.key]);
  const rest = recents.filter((game) => !sessions[game.key]);
  const offers = Object.values(pending);

  return (
    <>
      {offers.map((offer) => (
        <PendingShortcutSection key={offer.shortcutId} pending={offer} />
      ))}
      {playing.length > 0 && (
        <PanelSection title="Playing">
          {playing.map((game) => (
            <Playing key={game.key} game={game} session={sessions[game.key]} />
          ))}
        </PanelSection>
      )}
      <PanelSection title="Recent">
        {rest.length === 0 && playing.length === 0 && offers.length === 0 && (
          <PanelSectionRow>
            <Field
              label="No games yet"
              description="Start a Steam game. Hydra adds it and counts your playtime."
              bottomSeparator="none"
            />
          </PanelSectionRow>
        )}
        {rest.map((game, index) => (
          <PanelSectionRow key={game.key}>
            <GameRow
              game={game}
              last={index === rest.length - 1}
              attention={asksFolder(game.key) ? "Save folder needed" : null}
              onOpen={() => {
                click("recent_game");
                setRoute({ name: "game", key: game.key });
              }}
            />
          </PanelSectionRow>
        ))}
      </PanelSection>
    </>
  );
}
