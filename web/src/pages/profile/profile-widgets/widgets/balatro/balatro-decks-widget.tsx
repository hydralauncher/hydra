import { useRef, useState } from "react";
import cn from "classnames";
import type { WidgetProps } from "../widget-props";
import type { BalatroArt } from "./balatro-assets";
import { DECK_IDS } from "./balatro-constants";
import { readDecks } from "./balatro-data";
import { juice } from "./balatro-motion";
import { CardImg, StickerImg } from "./balatro-parts";
import type { BalatroDeck } from "./balatro-types";
import { BalatroWidget, Panel, type BalatroView } from "./balatro-widget";

const winRate = (wins: number, losses: number) =>
  wins + losses ? Math.round((wins / (wins + losses)) * 100) : 0;

function Pile({
  id,
  deck,
  art,
  big,
}: Readonly<{
  id: string;
  deck: BalatroDeck | undefined;
  art: BalatroArt;
  big?: boolean;
}>) {
  return (
    <span className={cn("bal-cw bal-pile", { "bal-pile--big": big })}>
      <CardImg art={art} id={id} />
      <StickerImg
        art={art}
        stake={deck?.highestStakeWon ?? 0}
        className="bal-stk"
      />
    </span>
  );
}

function Description({ html }: Readonly<{ html: string }>) {
  return <span dangerouslySetInnerHTML={{ __html: html }} />;
}

type DecksMode = "grid" | "stack" | "split";

function DecksPanel({
  view,
  mode,
  compact,
}: Readonly<{ view: BalatroView; mode: DecksMode; compact: boolean }>) {
  const { data, art, text } = view;
  const { w, h } = view.size;
  const played = new Map(
    readDecks(data)
      .filter((deck) => deck.wins + deck.losses > 0)
      .map((deck) => [deck.id, deck])
  );
  const [picked, setPicked] = useState<string | null>(null);
  const heroRef = useRef<HTMLDivElement>(null);
  const fallback =
    [...played.values()].sort(
      (a, b) => b.wins + b.losses - (a.wins + a.losses)
    )[0]?.id ?? "b_red";
  const selected =
    picked && (DECK_IDS as readonly string[]).includes(picked)
      ? picked
      : fallback;

  const pick = (id: string) => {
    setPicked(id);
    requestAnimationFrame(() => {
      const card =
        heroRef.current?.querySelector<HTMLElement>(".bal-on .bal-cw");
      if (card) juice(card, 0.25, 0.06);
    });
  };

  const hero = (
    <div className="bal-hset bal-hset--decks" ref={heroRef}>
      {DECK_IDS.map((id) => {
        const deck = played.get(id);
        const wins = deck?.wins ?? 0;
        const losses = deck?.losses ?? 0;
        const rate = winRate(wins, losses);
        return (
          <div
            key={id}
            className={cn("bal-dhero", { "bal-on": id === selected })}
          >
            <Pile id={id} deck={deck} art={art} big />
            <div className="bal-dinfo">
              <div className="bal-dn">{text.name(id)}</div>
              <div className="bal-dd">
                <Description html={text.deckDescription(id)} />
              </div>
              {deck ? (
                <>
                  <div className="bal-wl">
                    <span
                      className="bal-pill"
                      style={{ background: "var(--bal-green)" }}
                    >
                      {text.plural(
                        wins,
                        ["win", "wins"],
                        ["vitória", "vitórias"]
                      )}
                    </span>
                    <span
                      className="bal-pill"
                      style={{ background: "var(--bal-red)" }}
                    >
                      {text.plural(
                        losses,
                        ["loss", "losses"],
                        ["derrota", "derrotas"]
                      )}
                    </span>
                  </div>
                  <div className="bal-wr">
                    <i style={{ width: `${rate}%` }} />
                    <span>
                      {rate}% {text.T("win rate", "de vitórias")}
                    </span>
                  </div>
                </>
              ) : (
                <div className="bal-wl">
                  <span
                    className="bal-pill"
                    style={{ background: "var(--bal-grey)" }}
                  >
                    {text.T("Never played", "Nunca jogado")}
                  </span>
                </div>
              )}
            </div>
          </div>
        );
      })}
    </div>
  );

  const withSubtitle = h >= 4 || (w >= 3 && h >= 3);
  const subtitle = text.T(
    `${played.size} of 15 played · pick one`,
    `${played.size} de 15 jogados · escolha um`
  );

  const grid = (
    <div
      className={cn("bal-decks", {
        "bal-decks--compact": compact,
        "bal-decks--tight": mode === "stack" && compact,
        "bal-decks--roomy": w >= 4 && h >= 3,
      })}
    >
      {DECK_IDS.map((id) => {
        const deck = played.get(id);
        return (
          <button
            key={id}
            type="button"
            className={cn("bal-dk bal-tw", {
              "bal-dk--off": !deck,
              "bal-dk--sel": id === selected,
            })}
            aria-pressed={id === selected}
            onClick={() => pick(id)}
          >
            <Pile id={id} deck={deck} art={art} />
            <span className="bal-r">
              {deck ? (
                <>
                  <span className="bal-gr">{deck.wins}</span>·
                  <span className="bal-rd">{deck.losses}</span>
                </>
              ) : (
                "\u00a0"
              )}
            </span>
            <span className="bal-tp bal-dtp">
              <b>{text.name(id)}</b>
              <i>
                <Description html={text.deckDescription(id)} />
              </i>
              {deck ? (
                <>
                  <span className="bal-tkv">
                    <span>{text.T("Wins", "Vitórias")}</span>
                    <em className="bal-gr">{deck.wins}</em>
                  </span>
                  <span className="bal-tkv">
                    <span>{text.T("Losses", "Derrotas")}</span>
                    <em className="bal-rd">{deck.losses}</em>
                  </span>
                  <span className="bal-tkv">
                    <span>{text.T("Win rate", "Taxa de vitórias")}</span>
                    <em>{winRate(deck.wins, deck.losses)}%</em>
                  </span>
                </>
              ) : (
                <span className="bal-tkv">
                  <span>{text.T("Never played", "Nunca jogado")}</span>
                </span>
              )}
              {!withSubtitle && <span className="bal-pl">{subtitle}</span>}
            </span>
          </button>
        );
      })}
    </div>
  );

  let body = (
    <>
      {hero}
      {grid}
    </>
  );
  if (mode === "grid") body = grid;
  if (mode === "split") {
    body = (
      <div
        className="bal-split bal-fill"
        style={{ gridTemplateColumns: "1fr 1fr" }}
      >
        <div className="bal-stack" style={{ justifyContent: "center" }}>
          {hero}
        </div>
        <div className="bal-stack" style={{ justifyContent: "center" }}>
          {grid}
        </div>
      </div>
    );
  }

  return (
    <Panel
      title={text.label("b_decks")}
      subtitle={withSubtitle ? subtitle : undefined}
      className="bal-decks-panel"
    >
      {body}
    </Panel>
  );
}

function renderDecks(view: BalatroView) {
  const { w, h } = view.size;
  if (w === 2 && h === 2) return <DecksPanel view={view} mode="grid" compact />;
  if (w === 2) return <DecksPanel view={view} mode="stack" compact={h === 3} />;
  return <DecksPanel view={view} mode="split" compact={h === 2} />;
}

export function BalDecksWidget(props: Readonly<WidgetProps>) {
  return <BalatroWidget {...props} type="g_bal_decks" render={renderDecks} />;
}
