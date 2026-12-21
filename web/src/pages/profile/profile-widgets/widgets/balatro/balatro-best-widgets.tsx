import type { WidgetProps } from "../widget-props";
import { readFlag, readNumber, readString } from "./balatro-data";
import { formatScore } from "./balatro-parts";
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
  return (
    <div className="bal-big">
      {naneinf ? (
        formatScore(text, best, true)
      ) : (
        <CountUp value={best} format={text.num} />
      )}
    </div>
  );
}

function renderBest(view: BalatroView) {
  const { data, text } = view;
  const most = readString(data, "mostPlayedHand");
  const bossLabel = text.highScore("boss_streak");
  return (
    <Panel title={text.label("k_best_hand")}>
      <div className="bal-box bal-ctr">
        <BestScore view={view} />
      </div>
      <div className="bal-row" style={{ marginTop: 10 }}>
        <div className="bal-box2 bal-ctr">
          <div className="bal-lbl">{text.label("k_ante")}</div>
          <div className="bal-big bal-o" style={{ fontSize: 40 }}>
            {readNumber(data, "highestAnte")}
            <span style={{ fontSize: 22, color: "#fff" }}>/8</span>
          </div>
        </div>
        <div className="bal-box2 bal-ctr">
          <div className="bal-lbl">{text.label("ph_score_furthest_round")}</div>
          <div className="bal-big bal-o" style={{ fontSize: 40 }}>
            {readNumber(data, "highestRound")}
          </div>
        </div>
        <div className="bal-box2 bal-ctr">
          <div className="bal-lbl">{text.label("k_money")}</div>
          <div className="bal-big bal-g" style={{ fontSize: 40 }}>
            ${readNumber(data, "mostMoney")}
          </div>
        </div>
      </div>
      <div
        className="bal-box"
        style={{
          marginTop: 10,
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          gap: 10,
        }}
      >
        <span className="bal-lbl">{text.highScore("poker_hand")}</span>
        <span
          className="bal-pill"
          style={{ background: "var(--bal-orange)", fontSize: 18 }}
        >
          {most ? text.hand(most) : "–"}
        </span>
      </div>
      <div
        className="bal-row"
        style={{ marginTop: 8, fontSize: 16, color: "#d6e2e4" }}
      >
        <span>
          {text.T("Wins", "Vitórias")}{" "}
          <b className="bal-gr" style={{ fontWeight: "normal" }}>
            {readNumber(data, "wins")}
          </b>{" "}
          · {text.T("Losses", "Derrotas")}{" "}
          <b className="bal-rd" style={{ fontWeight: "normal" }}>
            {readNumber(data, "losses")}
          </b>
        </span>
        <span style={{ textAlign: "right" }}>
          {bossLabel.split(" ").length > 4
            ? text.T("Boss streak", "Chefes seguidos")
            : bossLabel}{" "}
          <b className="bal-o" style={{ fontWeight: "normal" }}>
            {readNumber(data, "bossStreak")}
          </b>
        </span>
      </div>
    </Panel>
  );
}

function renderBestMini(view: BalatroView) {
  const { data, text } = view;
  return (
    <Panel
      variant="mini"
      title={text.label("k_best_hand")}
      color="var(--bal-blue)"
    >
      <div className="bal-box bal-ctr" style={{ padding: "6px 8px" }}>
        <div className="bal-big" style={{ fontSize: 44 }}>
          {formatScore(
            text,
            readNumber(data, "bestHand"),
            readFlag(data, "naneinf")
          )}
        </div>
      </div>
      <div className="bal-m1">
        {text.label("k_ante")}{" "}
        <span className="bal-o">{readNumber(data, "highestAnte")}</span> ·{" "}
        {text.label("ph_score_furthest_round")}{" "}
        <span className="bal-o">{readNumber(data, "highestRound")}</span>
      </div>
    </Panel>
  );
}

export function BalBestWidget(props: Readonly<WidgetProps>) {
  return <BalatroWidget {...props} type="g_bal_best" render={renderBest} />;
}

export function BalBestMiniWidget(props: Readonly<WidgetProps>) {
  return (
    <BalatroWidget {...props} type="g_bal_best_mini" render={renderBestMini} />
  );
}
