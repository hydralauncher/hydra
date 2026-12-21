import cn from "classnames";
import type { WidgetProps } from "../widget-props";
import type { BalatroArt } from "./balatro-assets";
import { readJoker, readJokers, readNumber } from "./balatro-data";
import { CardImg, RarityPill, StickerImg } from "./balatro-parts";
import type { BalatroText } from "./balatro-text";
import type { BalatroJoker } from "./balatro-types";
import { BalatroWidget, Panel, type BalatroView } from "./balatro-widget";

const jokerLabel = (text: BalatroText, joker: BalatroJoker) =>
  `${text.name(joker.id)}, ${text.t("widget_bal_ui_rounds_completed")}: ${joker.rounds}`;

function JokerTip({
  joker,
  text,
  used,
}: Readonly<{ joker: BalatroJoker; text: BalatroText; used?: number }>) {
  return (
    <span className="bal-tp bal-ktp">
      <b>{text.name(joker.id)}</b>
      <span className="bal-ctr">
        <RarityPill text={text} rarity={joker.rarity} />
      </span>
      <span className="bal-tkv">
        <span>{text.t("widget_bal_ui_rounds_completed")}</span>
        <em>{joker.rounds}</em>
      </span>
      <span className="bal-tkv">
        <span>{text.t("widget_bal_ui_wins")}</span>
        <em className="bal-gr">{joker.wins}</em>
      </span>
      <span className="bal-tkv">
        <span>{text.t("widget_bal_ui_losses")}</span>
        <em className="bal-rd">{joker.losses}</em>
      </span>
      {used !== undefined && (
        <span className="bal-tkv">
          <span>{text.t("widget_bal_ui_jokers_used")}</span>
          <em>{used}</em>
        </span>
      )}
    </span>
  );
}

function JokerCard({
  joker,
  art,
  small,
}: Readonly<{ joker: BalatroJoker; art: BalatroArt; small?: boolean }>) {
  const size = small ? undefined : "bal-card--l";
  return (
    <span className="bal-cw">
      <CardImg art={art} id={joker.id} className={size} />
      <StickerImg
        art={art}
        stake={joker.highestStakeWon}
        className={cn("bal-card bal-sticker", size)}
      />
    </span>
  );
}

function JokerStats({
  joker,
  text,
}: Readonly<{ joker: BalatroJoker; text: BalatroText }>) {
  return (
    <>
      <div className="bal-kv">
        <span>{text.t("widget_bal_ui_rounds_completed")}</span>
        <b>{joker.rounds}</b>
      </div>
      <div className="bal-kv">
        <span>{text.t("widget_bal_ui_wins")}</span>
        <b className="bal-gr">{joker.wins}</b>
      </div>
      <div className="bal-kv">
        <span>{text.t("widget_bal_ui_losses")}</span>
        <b className="bal-rd">{joker.losses}</b>
      </div>
    </>
  );
}

const JOKER_NAME_STYLE = {
  fontSize: 28,
  lineHeight: 1.05,
  textShadow: "0 2px 0 rgba(0,0,0,.4)",
};

function NoJokers({ text }: Readonly<{ text: BalatroText }>) {
  return (
    <div className="bal-ctr bal-lbl bal-none">
      {text.t("widget_bal_ui_no_jokers_used_yet")}
    </div>
  );
}

function renderTopJoker({ data, art, text, size }: BalatroView) {
  const top = readJoker(data, "top");
  const title = text.t("widget_bal_ui_favorite_joker");
  const mini = size.w === 1;
  if (!top) {
    return (
      <Panel variant={mini ? "mini" : undefined} title={title}>
        <NoJokers text={text} />
      </Panel>
    );
  }
  const used = readNumber(data, "jokersUsed");
  const usedLine = text.t("widget_bal_ui_jokers_used_count", { used });
  if (mini && size.h === 1) {
    return (
      <Panel variant="mini" title={title}>
        <div className="bal-hero bal-fill" style={{ gap: 10 }}>
          <button
            type="button"
            className="bal-tw bal-jk-tiny"
            aria-label={jokerLabel(text, top)}
          >
            <JokerCard joker={top} art={art} small />
            <JokerTip joker={top} text={text} used={used} />
          </button>
          <div className="bal-stack" style={{ gap: 6 }}>
            <div style={{ fontSize: 17, lineHeight: 1.05 }}>
              {text.name(top.id)}
            </div>
            <div className="bal-lbl">
              {text.t("widget_bal_ui_rounds")}{" "}
              <span className="bal-o">{top.rounds}</span>
            </div>
          </div>
        </div>
      </Panel>
    );
  }
  if (mini || size.h >= 3) {
    return (
      <Panel
        variant={mini ? "mini" : undefined}
        title={title}
        className="bal-spread"
      >
        <div className="bal-ctr bal-fill bal-stack bal-jk-solo">
          <button
            type="button"
            className="bal-tw"
            aria-label={jokerLabel(text, top)}
          >
            <JokerCard joker={top} art={art} small={mini} />
            <JokerTip joker={top} text={text} used={mini ? used : undefined} />
          </button>
          <div
            style={mini ? { fontSize: 18, lineHeight: 1.05 } : JOKER_NAME_STYLE}
          >
            {text.name(top.id)}
          </div>
          <RarityPill text={text} rarity={top.rarity} />
        </div>
        {mini ? (
          <div className="bal-kv" style={{ marginBottom: 0 }}>
            <span>{text.t("widget_bal_ui_rounds")}</span>
            <b>{top.rounds}</b>
          </div>
        ) : (
          <div>
            <JokerStats joker={top} text={text} />
            <div className="bal-ws" style={{ margin: "4px 0 0" }}>
              {usedLine}
            </div>
          </div>
        )}
      </Panel>
    );
  }
  return (
    <Panel title={title}>
      <div className="bal-hero">
        <button
          type="button"
          className="bal-tw"
          aria-label={jokerLabel(text, top)}
        >
          <JokerCard joker={top} art={art} />
          <JokerTip joker={top} text={text} />
        </button>
        <div>
          <div style={JOKER_NAME_STYLE}>{text.name(top.id)}</div>
          <div style={{ margin: "8px 0 12px" }}>
            <RarityPill text={text} rarity={top.rarity} />
          </div>
          <JokerStats joker={top} text={text} />
        </div>
      </div>
      <div className="bal-ws" style={{ margin: "10px 0 0" }}>
        {usedLine}
      </div>
    </Panel>
  );
}

function JokerRow({
  view,
  jokers,
  named,
  small,
  big,
}: Readonly<{
  view: BalatroView;
  jokers: BalatroJoker[];
  named: boolean;
  small: boolean;
  big?: boolean;
}>) {
  const { art, text } = view;
  return (
    <div
      className={cn("bal-jrow bal-fill", {
        "bal-jrow--named": named,
        "bal-jrow--small": small,
        "bal-jrow--big": big,
      })}
    >
      {jokers.map((joker) => (
        <button
          type="button"
          key={joker.id}
          className="bal-jit bal-tw"
          aria-label={jokerLabel(text, joker)}
        >
          <JokerCard joker={joker} art={art} small />
          <span className="bal-jtx">
            {named && <span className="bal-cname">{text.name(joker.id)}</span>}
            <span className="bal-n bal-o">{joker.rounds}</span>
          </span>
          <JokerTip joker={joker} text={text} />
        </button>
      ))}
    </div>
  );
}

function renderTopFive(view: BalatroView) {
  const { data, art, text, size } = view;
  const five = readJokers(data, "jokers").slice(0, 5);
  const title = text.t("widget_bal_ui_favorite_jokers");
  const strip = size.h === 1;
  if (five.length === 0) {
    return (
      <Panel variant={strip ? "strip" : undefined} title={title}>
        <NoJokers text={text} />
      </Panel>
    );
  }
  const count = five.length;
  const subtitle = text.t("widget_bal_ui_top_jokers", { count });
  if (strip || size.w >= 3) {
    return (
      <Panel
        variant={strip ? "strip" : undefined}
        title={title}
        subtitle={strip ? undefined : subtitle}
      >
        <JokerRow
          view={view}
          jokers={five}
          named={size.w >= 3}
          small={strip}
          big={!strip && size.w >= 4}
        />
      </Panel>
    );
  }
  return (
    <Panel title={title} subtitle={subtitle}>
      <div className="bal-fan">
        {five.map((joker, index) => {
          const offset = index - (count - 1) / 2;
          return (
            <button
              type="button"
              key={joker.id}
              className="bal-tw"
              aria-label={jokerLabel(text, joker)}
              style={{
                transform: `translateX(calc(-50% + ${offset * 66}px)) translateY(${Math.abs(offset) ** 2 * 5}px) rotate(${offset * 6}deg)`,
                zIndex: index + 1,
              }}
            >
              <JokerCard joker={joker} art={art} />
              <span className="bal-n bal-o">{joker.rounds}</span>
              <JokerTip joker={joker} text={text} />
            </button>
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
