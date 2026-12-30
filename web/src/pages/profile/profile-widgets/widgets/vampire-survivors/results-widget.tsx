import { useTranslation } from "react-i18next";
import { readResults, type ResultsValue } from "./vampire-survivors-data";
import { playTime } from "./vampire-survivors-format";
import { uiText } from "./vampire-survivors-names";
import {
  Card,
  Line,
  Panel,
  Sprite,
  ONE_COLUMN_BELOW,
  SHORT_BELOW,
} from "./vampire-survivors-parts";
import {
  vampireSurvivorsWidget,
  type VampireSurvivorsView,
} from "./vampire-survivors-widget";

const SHORT_ROWS = 3;
const LONG_FIGURE = 9;
const FIGURE_SIZE = 40;
const LONG_FIGURE_SIZE = 36;

function Results({
  view,
  value,
}: Readonly<{ view: VampireSurvivorsView; value: ResultsValue }>) {
  const { t, i18n } = useTranslation("user_profile");
  const { language } = i18n;
  const { items } = view.names;
  const label = (id: string) => uiText(view.names, language, id);
  const { number } = view.text;

  if (view.box.w < ONE_COLUMN_BELOW) {
    const kills = number(value.kills);
    return (
      <Panel className="vs-results vs-results--single">
        <span className="vs-dim vs-cut vs-center">{label("kills")}</span>
        <span className="vs-row vs-center vs-results__row">
          <Sprite view={view} sheet="icons" name="ui_SkullToken" zoom={3} />
          <span
            className="vs-gold"
            style={{
              fontSize:
                kills.length > LONG_FIGURE ? LONG_FIGURE_SIZE : FIGURE_SIZE,
            }}
          >
            {kills}
          </span>
        </span>
      </Panel>
    );
  }

  const rows = [
    [
      items.OROLOGION,
      label("survived"),
      playTime(language, value.seconds / 60),
    ],
    ["ui_SkullToken", label("kills"), number(value.kills)],
    [items.COIN, label("gold"), number(value.gold)],
    [items.TREASURE, label("chests"), number(value.chests)],
    [items.ROAST, label("chickens"), number(value.chickens)],
    [items.GEM, label("gems"), number(value.gems)],
    [items.RELIC_GOLDENEGG, label("eggs"), number(value.eggs)],
    value.runs
      ? [
          items.RELIC_MAP,
          t("widget_vampire_survivors_runs"),
          number(value.runs),
        ]
      : null,
  ].filter((row): row is string[] => row !== null);
  const isShort = view.box.h < SHORT_BELOW;

  return (
    <Panel
      title={isShort ? undefined : label("results")}
      className={isShort ? "vs-results vs-results--short" : "vs-results"}
    >
      <div className="vs-rows">
        {rows
          .slice(0, isShort ? SHORT_ROWS : rows.length)
          .map(([icon, title, figure], index) => (
            <Line
              key={icon}
              view={view}
              icon={icon}
              label={title}
              value={figure}
              index={index}
            />
          ))}
      </div>
    </Panel>
  );
}

export const VampireSurvivorsResultsWidget =
  vampireSurvivorsWidget<ResultsValue>({
    type: "g_vampire_survivors_results",
    needsNames: true,
    read: readResults,
    summary: (value, text) =>
      text.t("widget_vampire_survivors_results_summary", {
        kills: text.number(value.kills),
        gold: text.number(value.gold),
      }),
    render: (value, view) => (
      <Card view={view}>{() => <Results view={view} value={value} />}</Card>
    ),
  });
