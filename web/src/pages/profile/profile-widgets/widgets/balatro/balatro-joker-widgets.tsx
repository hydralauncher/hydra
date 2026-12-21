import type { WidgetProps } from "../widget-props";
import type { BalatroArt } from "./balatro-assets";
import { readJoker, readJokers, readNumber } from "./balatro-data";
import { CardImg, RarityPill, StickerImg } from "./balatro-parts";
import type { BalatroText } from "./balatro-text";
import type { BalatroJoker } from "./balatro-types";
import { BalatroWidget, Panel, type BalatroView } from "./balatro-widget";

function JokerTip({
  joker,
  text,
}: Readonly<{ joker: BalatroJoker; text: BalatroText }>) {
  return (
    <span className="bal-tp">
      <b>{text.name(joker.id)}</b>
      <i>
        {text.T(
          `${joker.rounds} rounds · ${joker.wins}W ${joker.losses}L`,
          `${joker.rounds} rodadas · ${joker.wins}V ${joker.losses}D`
        )}
      </i>
      <RarityPill text={text} rarity={joker.rarity} />
    </span>
  );
}

function JokerCard({
  joker,
  art,
}: Readonly<{ joker: BalatroJoker; art: BalatroArt }>) {
  return (
    <span className="bal-cw">
      <CardImg art={art} id={joker.id} className="bal-card--l" />
      <StickerImg
        art={art}
        stake={joker.highestStakeWon}
        className="bal-card bal-card--l bal-sticker"
      />
    </span>
  );
}

function NoJokers({ text }: Readonly<{ text: BalatroText }>) {
  return (
    <div className="bal-ctr bal-lbl bal-none">
      {text.T("No jokers used yet", "Nenhum curinga usado ainda")}
    </div>
  );
}

function renderTopJoker({ data, art, text }: BalatroView) {
  const top = readJoker(data, "top");
  const title = text.T("Favorite Joker", "Curinga Favorito");
  if (!top) {
    return (
      <Panel title={title}>
        <NoJokers text={text} />
      </Panel>
    );
  }
  const used = readNumber(data, "jokersUsed");
  return (
    <Panel title={title}>
      <div className="bal-hero">
        <div className="bal-tw" tabIndex={0}>
          <JokerCard joker={top} art={art} />
          <JokerTip joker={top} text={text} />
        </div>
        <div>
          <div
            style={{
              fontSize: 28,
              lineHeight: 1.05,
              textShadow: "0 2px 0 rgba(0,0,0,.4)",
            }}
          >
            {text.name(top.id)}
          </div>
          <div style={{ margin: "8px 0 12px" }}>
            <RarityPill text={text} rarity={top.rarity} />
          </div>
          <div className="bal-kv">
            <span>{text.T("Rounds completed", "Rodadas concluídas")}</span>
            <b>{top.rounds}</b>
          </div>
          <div className="bal-kv">
            <span>{text.T("Wins", "Vitórias")}</span>
            <b className="bal-gr">{top.wins}</b>
          </div>
          <div className="bal-kv">
            <span>{text.T("Losses", "Derrotas")}</span>
            <b className="bal-rd">{top.losses}</b>
          </div>
        </div>
      </div>
      <div className="bal-ws" style={{ margin: "10px 0 0" }}>
        {text.T(`${used} jokers used`, `${used} curingas usados`)}
      </div>
    </Panel>
  );
}

function renderTopFive({ data, art, text }: BalatroView) {
  const five = readJokers(data, "jokers").slice(0, 5);
  const title = text.T("Favorite Jokers", "Curingas Favoritos");
  if (five.length === 0) {
    return (
      <Panel title={title}>
        <NoJokers text={text} />
      </Panel>
    );
  }
  const count = five.length;
  return (
    <Panel
      title={title}
      subtitle={text.T(
        `Top ${count} by rounds completed`,
        `Top ${count} por rodadas concluídas`
      )}
    >
      <div className="bal-fan">
        {five.map((joker, index) => {
          const offset = index - (count - 1) / 2;
          return (
            <div
              key={joker.id}
              className="bal-tw"
              tabIndex={0}
              style={{
                transform: `translateX(calc(-50% + ${offset * 66}px)) translateY(${Math.abs(offset) ** 2 * 5}px) rotate(${offset * 6}deg)`,
                zIndex: index + 1,
              }}
            >
              <JokerCard joker={joker} art={art} />
              <span className="bal-n bal-o">{joker.rounds}</span>
              <JokerTip joker={joker} text={text} />
            </div>
          );
        })}
      </div>
    </Panel>
  );
}

export function BalJokerWidget(props: Readonly<WidgetProps>) {
  return <BalatroWidget {...props} type="g_bal_jk1" render={renderTopJoker} />;
}

export function BalJokersWidget(props: Readonly<WidgetProps>) {
  return <BalatroWidget {...props} type="g_bal_jk5" render={renderTopFive} />;
}
