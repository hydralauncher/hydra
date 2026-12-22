import type { WidgetProps } from "../widget-props";
import { MAX_INSIGHT_LEVEL } from "./hades2-constants";
import { Hx2Video } from "./hades2-media";
import { Hades2Widget, type Hades2View } from "./hades2-widget";

const VIDEO_RATIO = 648 / 1152;
const QUEST = "QuestMaxCardUpgrade";

const maxedCount = ({ data }: Hades2View) =>
  data.arcana.cards.filter((card) => card.lv >= MAX_INSIGHT_LEVEL).length;

const label = (view: Hades2View) =>
  `${view.text.L("insights")}: ${view.text.L("maxed", { a: maxedCount(view), b: view.data.arcana.cards.length })}`;

function Head({ view }: Readonly<{ view: Hades2View }>) {
  const { text, data } = view;
  const ranks = data.arcana.cards.reduce(
    (sum, card) => sum + Math.max(0, card.lv - 1),
    0
  );
  return (
    <>
      <div className="t a">{text.L("insights")}</div>
      <div className="n num a">
        {maxedCount(view)}
        <span>/{data.arcana.cards.length}</span>
      </div>
      <div className="q a">{text.T("quest", QUEST)}</div>
      <div className="r a">{text.L("ranksUp", { n: text.N(ranks) })}</div>
    </>
  );
}

function render(view: Hades2View) {
  const tall = view.size === "1x3";
  const [width, left, top] = tall ? [956, -612, -20] : [1152, -584, -96];
  return (
    <>
      <Hx2Video
        className="iv"
        src={view.src("arc/insight.mp4")}
        poster={view.src("arc/insight.jpg")}
        reduced={view.reduced}
        style={{ width, height: Math.round(width * VIDEO_RATIO), left, top }}
      />
      <div className={tall ? "ab shade shade--tall" : "ab shade shade--wide"} />
      <div className={tall ? "hd hd--tall" : "hd hd--wide"}>
        <Head view={view} />
      </div>
    </>
  );
}

export function HxInsightWidget(props: Readonly<WidgetProps>) {
  return (
    <Hades2Widget
      {...props}
      type="g_hades2_insight"
      label={label}
      render={render}
    />
  );
}
