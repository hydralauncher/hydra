import type { WidgetProps } from "../widget-props";
import { readFlag, readNumber, readString } from "./balatro-data";
import {
  DetailTip,
  formatScore,
  ScoreFit,
  Stat,
  type DetailRow,
} from "./balatro-parts";
import {
  BalatroWidget,
  CountUp,
  Panel,
  type BalatroView,
} from "./balatro-widget";

function BestScore({ view }: Readonly<{ view: BalatroView }>) {
  const { data, text } = view;
  const naneinf = readFlag(data, "naneinf");
  const best = readNumber(data, "bestHand");
  return naneinf ? (
    <>{formatScore(text, best, true)}</>
  ) : (
    <ScoreFit>
      <CountUp value={best} format={text.score} />
    </ScoreFit>
  );
}

function AnteValue({ view }: Readonly<{ view: BalatroView }>) {
  return (
    <>
      {readNumber(view.data, "highestAnte")}
      <span style={{ fontSize: "0.55em", color: "#fff" }}>/8</span>
    </>
  );
}

function MostPlayed({ view }: Readonly<{ view: BalatroView }>) {
  const { data, text } = view;
  const most = readString(data, "mostPlayedHand");
  return (
    <span
      className="bal-pill"
      style={{ background: "var(--bal-orange)", fontSize: 18 }}
    >
      {most ? text.hand(most) : "–"}
    </span>
  );
}

function bestDetails(view: BalatroView): DetailRow[] {
  const { data, text } = view;
  const most = readString(data, "mostPlayedHand");
  return [
    [text.label("k_ante"), `${readNumber(data, "highestAnte")}/8`],
    [text.label("ph_score_furthest_round"), readNumber(data, "highestRound")],
    [text.label("k_money"), `$${readNumber(data, "mostMoney")}`, "bal-g"],
    [text.highScore("poker_hand"), most ? text.hand(most) : "–"],
    [text.t("widget_bal_ui_wins"), readNumber(data, "wins"), "bal-gr"],
    [text.t("widget_bal_ui_losses"), readNumber(data, "losses"), "bal-rd"],
    [text.t("widget_bal_ui_boss_streak"), readNumber(data, "bossStreak")],
  ];
}

function BestTip({ view }: Readonly<{ view: BalatroView }>) {
  const { data, text } = view;
  return (
    <DetailTip
      title={`${text.label("k_best_hand")}: ${formatScore(text, readNumber(data, "bestHand"), readFlag(data, "naneinf"))}`}
      rows={bestDetails(view)}
    />
  );
}

function renderFull(view: BalatroView) {
  const { data, text } = view;
  const bossLabel = text.highScore("boss_streak");
  return (
    <Panel title={text.label("k_best_hand")} className="bal-spread">
      <div className="bal-box bal-ctr">
        <div className="bal-big">
          <BestScore view={view} />
        </div>
      </div>
      <div className="bal-row">
        <Stat
          label={text.label("k_ante")}
          value={<AnteValue view={view} />}
          tone="bal-o"
        />
        <Stat
          label={text.label("ph_score_furthest_round")}
          value={readNumber(data, "highestRound")}
          tone="bal-o"
        />
        <Stat
          label={text.label("k_money")}
          value={`$${readNumber(data, "mostMoney")}`}
          tone="bal-g"
        />
      </div>
      <div
        className="bal-box"
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          gap: 10,
        }}
      >
        <span className="bal-lbl">{text.highScore("poker_hand")}</span>
        <MostPlayed view={view} />
      </div>
      <div className="bal-row" style={{ fontSize: 16, color: "#d6e2e4" }}>
        <span>
          {text.t("widget_bal_ui_wins")}{" "}
          <b className="bal-gr" style={{ fontWeight: "normal" }}>
            {readNumber(data, "wins")}
          </b>{" "}
          · {text.t("widget_bal_ui_losses")}{" "}
          <b className="bal-rd" style={{ fontWeight: "normal" }}>
            {readNumber(data, "losses")}
          </b>
        </span>
        <span style={{ textAlign: "right" }}>
          {bossLabel.split(" ").length > 4
            ? text.t("widget_bal_ui_boss_streak")
            : bossLabel}{" "}
          <b className="bal-o" style={{ fontWeight: "normal" }}>
            {readNumber(data, "bossStreak")}
          </b>
        </span>
      </div>
    </Panel>
  );
}

function renderMini(view: BalatroView) {
  const { data, text } = view;
  return (
    <Panel
      variant="mini"
      title={text.label("k_best_hand")}
      color="var(--bal-blue)"
      className="bal-spread"
    >
      <button
        type="button"
        className="bal-box bal-ctr bal-tw"

        style={{ padding: "6px 8px" }}
      >
        <div className="bal-big" style={{ fontSize: 40 }}>
          <BestScore view={view} />
        </div>
        <BestTip view={view} />
      </button>
      <div className="bal-m1">
        {text.label("k_ante")}{" "}
        <span className="bal-o">{readNumber(data, "highestAnte")}</span> ·{" "}
        {text.label("ph_score_furthest_round")}{" "}
        <span className="bal-o">{readNumber(data, "highestRound")}</span>
      </div>
    </Panel>
  );
}

function renderStrip(view: BalatroView) {
  const { data, text, size } = view;
  return (
    <Panel variant="strip" title={text.label("k_best_hand")}>
      <div className="bal-line">
        <Stat
          hero
          className="bal-line__wide"
          label={text.t("widget_bal_ui_score")}
          value={<BestScore view={view} />}
          tip={<BestTip view={view} />}
        />
        <Stat
          label={text.label("k_ante")}
          value={<AnteValue view={view} />}
          tone="bal-o"
        />
        <Stat
          label={text.label("ph_score_furthest_round")}
          value={readNumber(data, "highestRound")}
          tone="bal-o"
        />
        {size.w >= 3 && (
          <Stat
            label={text.label("k_money")}
            value={`$${readNumber(data, "mostMoney")}`}
            tone="bal-g"
          />
        )}
        {size.w >= 4 && (
          <div className="bal-box2 bal-stat bal-line__wide">
            <div className="bal-lbl">{text.highScore("poker_hand")}</div>
            <div style={{ marginTop: 6 }}>
              <MostPlayed view={view} />
            </div>
          </div>
        )}
      </div>
    </Panel>
  );
}

function renderBest(view: BalatroView) {
  const { w, h } = view.size;
  if (h === 1 && w === 1) return renderMini(view);
  if (h === 1) return renderStrip(view);
  return renderFull(view);
}

export function BalBestWidget(props: Readonly<WidgetProps>) {
  return <BalatroWidget {...props} type="g_bal_best" render={renderBest} />;
}
