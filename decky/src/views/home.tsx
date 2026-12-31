import { Field, Focusable, PanelSection, PanelSectionRow } from "@decky/ui";
import type { Game } from "../backend";
import { cloudLine, coverUrl, formatPlaytime, headerUrls, titleOf } from "../format";
import { useNow } from "../hooks";
import { needsFolder, playTimeNow, useStore, type RunningSession } from "../store";
import { click } from "../usage";
import { GameRow } from "./rows";
import { PendingShortcutSection } from "./shortcut";
import { ATTENTION, Art, Card, Icon, MUTED, Opt, Styles } from "./ui";

function formatTimer(milliseconds: number): string {
  const seconds = Math.floor(Math.max(0, milliseconds) / 1000);
  const pad = (value: number) => String(value).padStart(2, "0");
  const hours = Math.floor(seconds / 3600);
  const rest = `${pad(Math.floor((seconds % 3600) / 60))}:${pad(seconds % 60)}`;
  return hours > 0 ? `${hours}:${rest}` : rest;
}

/** What happens to the save of the game that runs. */
function saveLine(game: Game): { icon: "up" | "warn" | "cloud"; text: string; attention: boolean } | null {
  const cloud = game.cloud;
  if (!cloud?.available) return null;
  if (cloud.state === "conflict") return { icon: "warn", text: "Save conflict. This session won't upload.", attention: true };
  if (cloud.state === "remote-ahead") {
    return { icon: "warn", text: "Newer save in the cloud. This session won't upload.", attention: true };
  }
  // Says what to do, not what the session does: a save that turns partial
  // during play can still upload under the guard its launch left.
  if (cloud.state === "partial") {
    return { icon: "warn", text: "Last sync is incomplete. Sync again after you quit.", attention: true };
  }
  return cloud.automatic
    ? { icon: "up", text: "Save uploads when you quit", attention: false }
    : { icon: "cloud", text: "Automatic sync is off", attention: false };
}

function Playing({ game, session, asksFolder }: { game: Game; session: RunningSession; asksFolder: boolean }) {
  const now = useNow();
  const open = () => {
    click("playing_game");
    useStore.getState().setRoute({ name: "game", key: game.key });
  };
  const custom = game.shop === "custom";
  const save = saveLine(game);
  return (
    <PanelSectionRow>
      <Card>
        <Focusable className="hydra-lift" focusClassName="hydra-focus" noFocusRing onActivate={open} onClick={open}>
          {!custom && <Art urls={headerUrls(game)} style={{ width: "100%", aspectRatio: "460 / 215" }} />}
          <div style={{ padding: 12, display: "flex", flexDirection: "column", gap: 10 }}>
            <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
              {custom && <Art urls={[coverUrl(game)]} style={{ width: 54, height: 72, borderRadius: 3 }} />}
              <div className="hydra-ell" style={{ fontSize: 16, lineHeight: "20px", fontWeight: 600, color: "#fff" }}>
                {titleOf(game)}
              </div>
            </div>
            <div style={{ display: "flex", alignItems: "flex-end", justifyContent: "space-between", gap: 8 }}>
              <div>
                <div className="hydra-cap">This session</div>
                <div
                  style={{
                    fontSize: 28,
                    lineHeight: "30px",
                    fontWeight: 700,
                    color: "#fff",
                    fontVariantNumeric: "tabular-nums",
                    letterSpacing: "-0.3px",
                  }}
                >
                  {formatTimer(now - session.startedAt)}
                </div>
              </div>
              <div style={{ textAlign: "right" }}>
                <div className="hydra-cap">In total</div>
                <div style={{ fontSize: 16, lineHeight: "22px", fontWeight: 600, color: "#fff", fontVariantNumeric: "tabular-nums" }}>
                  {formatPlaytime(playTimeNow(session, now))}
                </div>
              </div>
            </div>
            {save && !asksFolder && (
              <>
                <div style={{ height: 1, background: "rgba(255, 255, 255, 0.08)" }} />
                <div
                  style={{
                    display: "flex",
                    alignItems: "center",
                    gap: 8,
                    fontSize: 12,
                    lineHeight: "16px",
                    color: save.attention ? ATTENTION : MUTED,
                  }}
                >
                  <Icon name={save.icon} size={16} />
                  <span>{save.text}</span>
                </div>
              </>
            )}
          </div>
        </Focusable>
        {asksFolder && (
          <Opt icon="file" title="Choose its save location" sub="After you quit the game" onPress={open} />
        )}
      </Card>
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
  const idle = recents.filter((game) => !sessions[game.key]);
  // A save that waits for the player comes before the rest.
  const asks = (game: Game) => asksFolder(game.key) || !!cloudLine(game.cloud)?.attention;
  const review = idle.filter(asks);
  const rest = idle.filter((game) => !asks(game));
  const offers = Object.values(pending);
  const row = (game: Game, button: "recent_game" | "review_game") => (
    <PanelSectionRow key={game.key}>
      <GameRow
        game={game}
        attention={asksFolder(game.key) ? "Save location needed" : null}
        onOpen={() => {
          click(button);
          setRoute({ name: "game", key: game.key });
        }}
      />
    </PanelSectionRow>
  );

  return (
    <>
      <Styles />
      {(offers.length > 0 || playing.length > 0) && (
        <PanelSection title="Playing">
          {offers.map((offer) => (
            <PendingShortcutSection key={offer.shortcutId} pending={offer} />
          ))}
          {playing.map((game) => (
            <Playing key={game.key} game={game} session={sessions[game.key]} asksFolder={asksFolder(game.key)} />
          ))}
        </PanelSection>
      )}
      {review.length > 0 && (
        <PanelSection title="Saves to review">{review.map((game) => row(game, "review_game"))}</PanelSection>
      )}
      {(rest.length > 0 || (review.length === 0 && playing.length === 0 && offers.length === 0)) && (
        <PanelSection title="Recent">
          {rest.length === 0 && (
            <PanelSectionRow>
              <Field
                label="No games yet"
                description="Start a Steam game. Hydra adds it and counts your playtime."
                bottomSeparator="none"
              />
            </PanelSectionRow>
          )}
          {rest.map((game) => row(game, "recent_game"))}
        </PanelSection>
      )}
    </>
  );
}
