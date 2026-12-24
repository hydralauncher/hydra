import type { CSSProperties } from "react";
import cn from "classnames";
import { delay, Picture } from "../slot-game/stats-parts";
import {
  amount,
  clock,
  ownedOf,
  playtime,
  playtimeParts,
} from "./nine-sols-data";
import { isNarrow, isRow } from "./nine-sols-layout";
import {
  Backdrop,
  Comic,
  Frames,
  Head,
  Label,
  Note,
  Toy,
} from "./nine-sols-parts";
import { nineSolsWidget, type NineSolsView } from "./nine-sols-widget";

const BOSS_STAGGER_SECONDS = 0.09;
const BOSSES_STRIP_MIN_PX = 960;
const BOSSES_SIDE_MIN_PX = 700;
const BOSS_GAP_PX = 8;
const BOSS_COUNT = 8;
const BOSSES_LAYOUT = {
  strip: { columns: 8, slant: 34, paddingX: 36, paddingY: 28 },
  side: { columns: 4, slant: 24, paddingX: 36, paddingY: 28 },
  stack: { columns: 4, slant: 14, paddingX: 20, paddingY: 108 },
  headMaxPx: 230,
  headShare: 0.21,
  stackHeadPadding: 28,
};
const DEATHS_LAYOUT = {
  wide: {
    labelShare: 0.5,
    yiPx: 376,
    figureShare: 0.56,
    figureSize: 220,
    noteShare: 0.52,
  },
  medium: {
    labelShare: 0.5,
    yiPx: 258,
    figureShare: 0.64,
    figureSize: 180,
    noteShare: 0.48,
  },
  narrow: {
    labelShare: 0.4,
    yiPx: 178,
    figureShare: 0.84,
    figureSize: 150,
    noteShare: 0.42,
  },
  column: {
    labelShare: 0.5,
    yiPx: 218,
    figureShare: 0.84,
    figureSize: 112,
    noteShare: 0,
  },
};
const DEATHS_WIDE_MIN_PX = 700;
const PACE_LAYOUT = {
  small: {
    yiPx: 125,
    figure: 74,
    label: 25,
    figureShare: 0.62,
    textShare: 0.5,
    hasNote: false,
  },
  row: {
    yiPx: 158,
    figure: 96,
    label: 28,
    figureShare: 0.6,
    textShare: 0.6,
    hasNote: true,
  },
  narrowRow: {
    yiPx: 140,
    figure: 96,
    label: 28,
    figureShare: 0.52,
    textShare: 0.5,
    hasNote: false,
  },
  tall: {
    yiPx: 273,
    figure: 136,
    label: 38,
    figureShare: 0.66,
    textShare: 0.46,
    hasNote: true,
  },
  narrowTall: {
    yiPx: 212,
    figure: 136,
    label: 38,
    figureShare: 0.66,
    textShare: 0.36,
    hasNote: true,
  },
};
const PACE_NOTE_SIZE = 17;
const PARRY = { frames: 14, seconds: 1.1 };
const HOURS_WIDE_MIN_PX = 700;
const HOURS_LAYOUT = {
  small: { figureShare: 0.64, figure: 60, labelShare: 0.45, label: 28 },
  row: { figureShare: 0.48, figure: 96, labelShare: 0.44, label: 31 },
  tall: { figureShare: 0.9, figure: 150, labelShare: 0.88, label: 36 },
  wide: { figureShare: 0.56, figure: 176, labelShare: 0.6, label: 42 },
};
const LEVEL_LAYOUT = {
  small: { artPx: 118, figure: 70, label: 36 },
  row: { artPx: 164, figure: 96, label: 42 },
  tall: { artPx: 240, figure: 124, label: 27 },
  figureShare: 0.84,
  paddingX: 48,
  tallPaddingX: 32,
  note: 18,
};
const RECORD_TALL_MIN_PX = 600;
const RECORD_SIDE_WIDE_PX = 760;
const RECORD_SIDE = {
  wide: { panelShare: 0.56, time: 122, label: 31 },
  list: { panelShare: 0.55, time: 86, label: 24 },
  paddingX: 60,
  level: 62,
  levelNote: 20,
  tile: { label: 20, value: 48 },
  row: { label: 18, value: 34 },
};
const RECORD_LAYOUT = {
  paddingX: 48,
  factGap: 12,
  factPadding: 14,
  timeShare: 0.62,
  levelShare: 0.34,
};
const DYING = { frames: 4, seconds: 0.9 };
const MIN_DEATHS_FOR_PACE = 5;
const MAX_LEVEL = 30;
const LEVELS = Array.from({ length: MAX_LEVEL }, (_, index) => index + 1);

const bossMode = (width: number) => {
  if (width >= BOSSES_STRIP_MIN_PX) return "strip";
  return width >= BOSSES_SIDE_MIN_PX ? "side" : "stack";
};

const bossStrip = (
  { columns, slant }: { columns: number; slant: number },
  area: { w: number; h: number }
) => {
  const rows = BOSS_COUNT / columns;
  const step = (area.w + BOSS_GAP_PX - slant) / columns;
  const height = (area.h - BOSS_GAP_PX * (rows - 1)) / rows;
  return { columns, slant, step, height, width: step - BOSS_GAP_PX + slant };
};

const deathsLayout = (box: NineSolsView["box"], isWide: boolean) => {
  if (isNarrow(box)) return DEATHS_LAYOUT.column;
  if (!isWide) return DEATHS_LAYOUT.narrow;
  return box.w >= DEATHS_WIDE_MIN_PX
    ? DEATHS_LAYOUT.wide
    : DEATHS_LAYOUT.medium;
};

const paceLayout = (box: NineSolsView["box"], isWide: boolean) => {
  if (!isRow(box)) return isWide ? PACE_LAYOUT.tall : PACE_LAYOUT.narrowTall;
  if (isNarrow(box)) return PACE_LAYOUT.small;
  return isWide ? PACE_LAYOUT.row : PACE_LAYOUT.narrowRow;
};

const bossesLeft = ({ t }: NineSolsView["text"], total: number, all: number) =>
  total === all
    ? t("widget_nine_sols_bosses_all")
    : t("widget_nine_sols_bosses_left", { count: all - total });

export const NineSolsBossesWidget = nineSolsWidget({
  type: "g_nine_sols_bosses",
  needsNames: true,
  read: (data, names) => ownedOf(data.ids, names.bosses),
  summary: ({ owned, total }, { t }) =>
    t("widget_nine_sols_bosses_summary", { total, all: owned.length }),
  render: ({ owned, total }, view) => {
    const { box, isSmall, names, text } = view;
    const figure = `${total}/${owned.length}`;
    const left = bossesLeft(text, total, owned.length);
    if (isSmall) {
      return (
        <div className="nine-sols-eyes">
          <div className="nine-sols-eyes__art">
            <Backdrop view={view} id="ui/eyes-open" />
            <Backdrop
              view={view}
              id="ui/eyes-shut"
              className="nine-sols-eyes__shut"
            />
          </div>
          <div className="nine-sols-eyes__text">
            <Comic width={box.w * 0.4} size={54}>
              {figure}
            </Comic>
            <span>
              <Label
                width={box.w * 0.5}
                size={26}
                className="nine-sols-eyes__label"
              >
                {text.t("widget_nine_sols_bosses")}
              </Label>
              <Note width={box.w * 0.5} size={16}>
                {left}
              </Note>
            </span>
          </div>
        </div>
      );
    }
    const mode = bossMode(box.w);
    const isSide = mode !== "stack";
    const layout = BOSSES_LAYOUT[mode];
    const headWidth = isSide
      ? Math.min(BOSSES_LAYOUT.headMaxPx, box.w * BOSSES_LAYOUT.headShare)
      : box.w - BOSSES_LAYOUT.stackHeadPadding;
    const strip = bossStrip(layout, {
      w: box.w - layout.paddingX - (isSide ? headWidth : 0),
      h: box.h - layout.paddingY,
    });
    return (
      <div
        className={
          isSide ? "nine-sols-split" : "nine-sols-split nine-sols-split--stack"
        }
      >
        <Head
          width={headWidth}
          size={124}
          isRow={!isSide}
          figure={figure}
          label={text.t("widget_nine_sols_bosses_beaten")}
          note={left}
        />
        <div
          className="nine-sols-bosses"
          style={{ "--slant": `${strip.slant}px` } as CSSProperties}
        >
          {names.bosses.map(([id, name, faceY], index) => (
            <span
              key={id}
              className={
                owned[index]
                  ? "nine-sols-boss"
                  : "nine-sols-boss nine-sols-boss--standing"
              }
              style={{
                left: (index % strip.columns) * strip.step,
                top:
                  Math.floor(index / strip.columns) *
                  (strip.height + BOSS_GAP_PX),
                width: strip.width,
                height: strip.height,
                ...delay(index * BOSS_STAGGER_SECONDS),
              }}
            >
              <Backdrop
                view={view}
                id={mode === "strip" ? `boss/${id}` : `boss-wide/${id}`}
                className="nine-sols-boss__art"
                style={
                  mode === "strip"
                    ? { objectPosition: `50% ${faceY}%` }
                    : undefined
                }
              />
              <span
                className="nine-sols-boss__name"
                style={{ right: strip.slant }}
              >
                {mode === "strip" && owned[index] && (
                  <Picture view={view} id={`boss-name/${id}`} />
                )}
                <Note width={strip.width - strip.slant - 2} size={16}>
                  {owned[index] ? name : "???"}
                </Note>
              </span>
            </span>
          ))}
        </div>
      </div>
    );
  },
});

export const NineSolsDeathsWidget = nineSolsWidget({
  type: "g_nine_sols_deaths",
  read: (data) => {
    const deaths = amount(data.deaths);
    return deaths === null
      ? null
      : { deaths, seconds: amount(data.playtimeSeconds) };
  },
  summary: ({ deaths }, { t, number }) =>
    t("widget_nine_sols_deaths_summary", { deaths: number(deaths) }),
  render: ({ deaths, seconds }, view) => {
    const { box, isSmall, isWide } = view;
    const { t, number } = view.text;
    const label = t("widget_nine_sols_deaths", { count: deaths });
    if (isSmall) {
      return (
        <div className="nine-sols-knocked">
          <Comic
            width={box.w * 0.56}
            size={70}
            className="nine-sols-knocked__figure"
          >
            {number(deaths)}
          </Comic>
          <Label width={box.w * 0.5} size={29}>
            {label}
          </Label>
          <Picture view={view} id="ui/knocked" />
        </div>
      );
    }
    const layout = deathsLayout(box, isWide);
    return (
      <div
        className={cn("nine-sols-deaths", {
          "nine-sols-deaths--column": isNarrow(box),
        })}
      >
        <Backdrop view={view} id="ui/ink" />
        <Frames
          view={view}
          id="ui/dying"
          count={DYING.frames}
          seconds={DYING.seconds}
          width={layout.yiPx}
          className="nine-sols-deaths__yi"
        />
        <div className="nine-sols-deaths__text">
          <Comic
            width={box.w * layout.figureShare}
            size={layout.figureSize}
            className="nine-sols-deaths__figure"
          >
            {number(deaths)}
          </Comic>
          <Label width={box.w * layout.labelShare} size={50}>
            {label}
          </Label>
          {layout.noteShare > 0 && seconds !== null && deaths > 0 && (
            <Note
              width={box.w * layout.noteShare}
              size={20}
              wraps
              className="nine-sols-deaths__note"
            >
              {t("widget_nine_sols_deaths_note", playtimeParts(seconds))}
            </Note>
          )}
        </div>
      </div>
    );
  },
});

export const NineSolsPaceWidget = nineSolsWidget({
  type: "g_nine_sols_pace",
  hasControls: true,
  read: (data) => {
    const deaths = amount(data.deaths);
    const seconds = amount(data.playtimeSeconds);
    if (deaths === null || !seconds || deaths < MIN_DEATHS_FOR_PACE) {
      return null;
    }
    return seconds / deaths;
  },
  summary: (pace, { t }) =>
    t("widget_nine_sols_pace_summary", { time: clock(pace) }),
  render: (pace, view) => {
    const { box, isWide, text } = view;
    const layout = paceLayout(box, isWide);
    const width = box.w * layout.textShare;
    return (
      <div
        className={cn("nine-sols-pace", {
          "nine-sols-pace--tall": !isRow(box),
        })}
      >
        <Toy
          label={text.t("widget_nine_sols_parry")}
          className="nine-sols-pace__yi"
        >
          {(plays) => (
            <>
              <Picture
                view={view}
                id="ui/spark"
                className="nine-sols-pace__spark"
              />
              <Frames
                view={view}
                id="strip/parry"
                count={PARRY.frames}
                seconds={PARRY.seconds}
                width={layout.yiPx}
                plays={plays}
              />
            </>
          )}
        </Toy>
        <div className="nine-sols-pace__text">
          <Comic
            width={box.w * layout.figureShare}
            size={layout.figure}
            className="nine-sols-pace__figure"
          >
            {clock(pace)}
          </Comic>
          <span>
            <Label
              width={width}
              size={layout.label}
              wraps={layout !== PACE_LAYOUT.row}
            >
              {text.t("widget_nine_sols_between_deaths")}
            </Label>
            {layout.hasNote && (
              <Note
                width={width}
                size={PACE_NOTE_SIZE}
                wraps
                className="nine-sols-pace__note"
              >
                {text.t("widget_nine_sols_pace_note")}
              </Note>
            )}
          </span>
        </div>
      </div>
    );
  },
});

const hoursLayout = (box: NineSolsView["box"]) => {
  if (isRow(box)) return isNarrow(box) ? "small" : "row";
  return box.w >= HOURS_WIDE_MIN_PX ? "wide" : "tall";
};

export const NineSolsHoursWidget = nineSolsWidget({
  type: "g_nine_sols_hours",
  read: (data) => amount(data.playtimeSeconds) || null,
  summary: (seconds, { t }) =>
    t("widget_nine_sols_hours_summary", playtimeParts(seconds)),
  render: (seconds, view) => {
    const { box, text } = view;
    const mode = hoursLayout(box);
    const { figureShare, figure, labelShare, label } = HOURS_LAYOUT[mode];
    return (
      <div className={`nine-sols-hours nine-sols-hours--${mode}`}>
        <Backdrop view={view} id="ui/hillside" />
        <Comic
          width={box.w * figureShare}
          size={figure}
          className="nine-sols-hours__figure"
        >
          {playtime(seconds)}
        </Comic>
        <Label
          width={box.w * labelShare}
          size={label}
          wraps={mode === "small"}
          className="nine-sols-hours__label"
        >
          {text.t("widget_nine_sols_hours_played")}
        </Label>
      </div>
    );
  },
});

const levelMode = (box: NineSolsView["box"]) => {
  if (!isRow(box)) return "tall";
  return isNarrow(box) ? "small" : "row";
};

export const NineSolsLevelWidget = nineSolsWidget({
  type: "g_nine_sols_level",
  read: (data) => amount(data.level) || null,
  summary: (level, { t }) =>
    t("widget_nine_sols_level_summary", { level, max: MAX_LEVEL }),
  render: (level, view) => {
    const { box, text } = view;
    const mode = levelMode(box);
    const { artPx, figure, label } = LEVEL_LAYOUT[mode];
    const labelWidth =
      mode === "tall"
        ? box.w - LEVEL_LAYOUT.tallPaddingX
        : box.w - artPx - LEVEL_LAYOUT.paddingX;
    return (
      <div className={`nine-sols-level nine-sols-level--${mode}`}>
        <span className="nine-sols-level__art" style={{ width: artPx }}>
          <Picture
            view={view}
            id="ui/flame"
            className="nine-sols-level__flame"
          />
          <Comic
            width={artPx * LEVEL_LAYOUT.figureShare}
            size={figure}
            className="nine-sols-level__figure"
          >
            {text.number(level)}
          </Comic>
        </span>
        <span className="nine-sols-level__label">
          <Label width={labelWidth} size={label}>
            {mode === "small"
              ? text.t("widget_nine_sols_level")
              : text.t("widget_nine_sols_level_of", { max: MAX_LEVEL })}
          </Label>
          {mode === "small" && (
            <Note
              width={labelWidth}
              size={LEVEL_LAYOUT.note}
              className="nine-sols-level__note"
            >
              {text.t("widget_nine_sols_of", { all: MAX_LEVEL })}
            </Note>
          )}
        </span>
        <span className="nine-sols-level__bar">
          {LEVELS.map((step) => (
            <i key={step} className={step <= level ? "is-lit" : undefined} />
          ))}
        </span>
      </div>
    );
  },
});

const countOf = (value: unknown, table: Parameters<typeof ownedOf>[1]) => ({
  total: ownedOf(value, table)?.total ?? 0,
  all: table.length,
});

interface RecordValue {
  seconds: number;
  deaths: number | null;
  level: number | null;
  bosses: { total: number; all: number };
  jades: { total: number; all: number };
}

interface RecordProps {
  value: RecordValue;
  view: NineSolsView;
}

const isTallRecord = ({ h }: NineSolsView["box"]) => h >= RECORD_TALL_MIN_PX;

const recordFacts = (
  { deaths, bosses, jades }: RecordValue,
  { t, number }: NineSolsView["text"]
) => {
  const facts: [label: string, value: string][] = [
    [t("widget_nine_sols_bosses"), `${bosses.total}/${bosses.all}`],
    [t("widget_nine_sols_jades"), `${jades.total}/${jades.all}`],
  ];
  if (deaths !== null) {
    facts.unshift([
      t("widget_nine_sols_deaths", { count: deaths }),
      number(deaths),
    ]);
  }
  return facts;
};

function RecordPoster({ value, view }: Readonly<RecordProps>) {
  const { seconds, level } = value;
  const { box } = view;
  const { t } = view.text;
  const facts = recordFacts(value, view.text);
  const { factGap, factPadding, timeShare, levelShare } = RECORD_LAYOUT;
  const inner = box.w - RECORD_LAYOUT.paddingX;
  const factWidth =
    (inner - factGap * (facts.length - 1)) / facts.length - factPadding;
  return (
    <div className="nine-sols-record">
      <Backdrop view={view} id="ui/record" />
      <Picture view={view} id="ui/yi" className="nine-sols-record__yi" />
      <div className="nine-sols-record__panel">
        <div className="nine-sols-record__top">
          <span>
            <Comic
              width={inner * timeShare}
              size={96}
              className="nine-sols-record__time"
            >
              {playtime(seconds)}
            </Comic>
            <Label width={inner * timeShare} size={26}>
              {t("widget_nine_sols_hours_with_yi")}
            </Label>
          </span>
          {level !== null && (
            <span className="nine-sols-record__level">
              <Comic width={inner * levelShare} size={52}>
                {t("widget_nine_sols_level_short", { level })}
              </Comic>
              <Note width={inner * levelShare} size={19}>
                {t("widget_nine_sols_of", { all: MAX_LEVEL })}
              </Note>
            </span>
          )}
        </div>
        <div className="nine-sols-record__facts">
          {facts.map(([label, value]) => (
            <span key={label}>
              <Comic width={factWidth} size={48}>
                {value}
              </Comic>
              <Note
                width={factWidth}
                size={19}
                className="nine-sols-record__fact"
              >
                {label}
              </Note>
            </span>
          ))}
        </div>
      </div>
    </div>
  );
}

/** The record beside Yi: tiles on a wide card, a list on a small one. */
function RecordSide({ value, view }: Readonly<RecordProps>) {
  const { seconds, level } = value;
  const { box } = view;
  const { t, number } = view.text;
  const isTiles = box.w >= RECORD_SIDE_WIDE_PX;
  const layout = isTiles ? RECORD_SIDE.wide : RECORD_SIDE.list;
  const factSize = isTiles ? RECORD_SIDE.tile : RECORD_SIDE.row;
  const panelWidth = box.w * layout.panelShare;
  const inner = panelWidth - RECORD_SIDE.paddingX;
  const facts = recordFacts(value, view.text);
  if (!isTiles && level !== null) {
    facts.unshift([t("widget_nine_sols_level"), number(level)]);
  }
  const { factGap, factPadding, timeShare, levelShare } = RECORD_LAYOUT;
  const topWidth = isTiles ? inner * timeShare : inner;
  const factWidth = isTiles
    ? (inner - factGap * (facts.length - 1)) / facts.length - factPadding
    : inner / 2 - factPadding;
  return (
    <div
      className={cn("nine-sols-record nine-sols-record--side", {
        "nine-sols-record--list": !isTiles,
      })}
    >
      <Backdrop view={view} id="ui/record" />
      <Picture view={view} id="ui/yi" className="nine-sols-record__yi" />
      <div className="nine-sols-record__panel" style={{ width: panelWidth }}>
        <div className="nine-sols-record__top">
          <span>
            <Comic
              width={topWidth}
              size={layout.time}
              className="nine-sols-record__time"
            >
              {playtime(seconds)}
            </Comic>
            <Label width={topWidth} size={layout.label}>
              {t("widget_nine_sols_hours_with_yi")}
            </Label>
          </span>
          {isTiles && level !== null && (
            <span className="nine-sols-record__level">
              <Comic width={inner * levelShare} size={RECORD_SIDE.level}>
                {t("widget_nine_sols_level_short", { level })}
              </Comic>
              <Note width={inner * levelShare} size={RECORD_SIDE.levelNote}>
                {t("widget_nine_sols_of", { all: MAX_LEVEL })}
              </Note>
            </span>
          )}
        </div>
        <div className="nine-sols-record__facts">
          {facts.map(([label, fact]) => (
            <span key={label}>
              <Comic width={factWidth} size={factSize.value}>
                {fact}
              </Comic>
              <Note
                width={factWidth}
                size={factSize.label}
                className="nine-sols-record__fact"
              >
                {label}
              </Note>
            </span>
          ))}
        </div>
      </div>
    </div>
  );
}

export const NineSolsRecordWidget = nineSolsWidget({
  type: "g_nine_sols_record",
  needsNames: true,
  read: (data, names) => {
    const seconds = amount(data.playtimeSeconds);
    if (!seconds) return null;
    return {
      seconds,
      deaths: amount(data.deaths),
      level: amount(data.level),
      bosses: countOf(data.bosses, names.bosses),
      jades: countOf(data.jades, names.jades),
    };
  },
  summary: ({ seconds, deaths, level, bosses, jades }, { t, number }) =>
    [
      t("widget_nine_sols_hours_summary", playtimeParts(seconds)),
      deaths === null
        ? ""
        : t("widget_nine_sols_deaths_summary", { deaths: number(deaths) }),
      level === null
        ? ""
        : t("widget_nine_sols_level_summary", { level, max: MAX_LEVEL }),
      t("widget_nine_sols_bosses_summary", bosses),
      t("widget_nine_sols_jades_summary", jades),
    ]
      .filter(Boolean)
      .join(" "),
  render: (value, view) =>
    isTallRecord(view.box) ? (
      <RecordPoster value={value} view={view} />
    ) : (
      <RecordSide value={value} view={view} />
    ),
});
