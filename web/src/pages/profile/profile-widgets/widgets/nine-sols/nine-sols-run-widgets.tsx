import type { CSSProperties } from "react";
import { delay, Picture } from "../slot-game/stats-parts";
import {
  amount,
  clock,
  ownedOf,
  playtime,
  playtimeParts,
} from "./nine-sols-data";
import { Backdrop, Comic, Frames, Head, Label, Note } from "./nine-sols-parts";
import { nineSolsWidget, type NineSolsView } from "./nine-sols-widget";

const BOSS_STAGGER_SECONDS = 0.09;
const BOSSES_WIDE_PX = 760;
const BOSS_GAP_PX = 8;
const BOSS_COUNT = 8;
const BOSSES_LAYOUT = {
  wide: { columns: 8, slant: 34, paddingX: 36, paddingY: 28 },
  narrow: { columns: 4, slant: 14, paddingX: 20, paddingY: 108 },
  headMaxPx: 230,
  headShare: 0.21,
  narrowHeadPadding: 28,
};
const DEATHS_LAYOUT = {
  wide: { yiPx: 376, figureShare: 0.56, figureSize: 220, noteShare: 0.52 },
  narrow: { yiPx: 204, figureShare: 0.84, figureSize: 150, noteShare: 0.46 },
};
const PACE_YI_PX = 176;
const PACE_TEXT_MAX_PX = 360;
const RECORD_LAYOUT = {
  paddingX: 48,
  factGap: 12,
  factPadding: 14,
  timeShare: 0.62,
  levelShare: 0.34,
};
const DYING_FRAMES = 4;
const MIN_DEATHS_FOR_PACE = 5;
const MAX_LEVEL = 30;
const LEVELS = Array.from({ length: MAX_LEVEL }, (_, index) => index + 1);

const bossStrip = (isWide: boolean, area: { w: number; h: number }) => {
  const { columns, slant } = isWide ? BOSSES_LAYOUT.wide : BOSSES_LAYOUT.narrow;
  const rows = BOSS_COUNT / columns;
  const step = (area.w + BOSS_GAP_PX - slant) / columns;
  const height = (area.h - BOSS_GAP_PX * (rows - 1)) / rows;
  return { columns, slant, step, height, width: step - BOSS_GAP_PX + slant };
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
    const isWide = box.w >= BOSSES_WIDE_PX;
    const { paddingX, paddingY } = isWide
      ? BOSSES_LAYOUT.wide
      : BOSSES_LAYOUT.narrow;
    const headWidth = isWide
      ? Math.min(BOSSES_LAYOUT.headMaxPx, box.w * BOSSES_LAYOUT.headShare)
      : box.w - BOSSES_LAYOUT.narrowHeadPadding;
    const strip = bossStrip(isWide, {
      w: box.w - paddingX - (isWide ? headWidth : 0),
      h: box.h - paddingY,
    });
    return (
      <div
        className={
          isWide ? "nine-sols-split" : "nine-sols-split nine-sols-split--stack"
        }
      >
        <Head
          width={headWidth}
          size={124}
          isRow={!isWide}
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
                id={`boss/${id}`}
                style={{ objectPosition: `50% ${faceY}%` }}
              />
              <span
                className="nine-sols-boss__name"
                style={{ right: strip.slant }}
              >
                {isWide && owned[index] && (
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
    const layout = isWide ? DEATHS_LAYOUT.wide : DEATHS_LAYOUT.narrow;
    return (
      <div className="nine-sols-deaths">
        <Backdrop view={view} id="ui/ink" />
        <Frames
          view={view}
          id="ui/dying"
          count={DYING_FRAMES}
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
          <Label width={box.w * 0.5} size={50}>
            {label}
          </Label>
          {seconds !== null && deaths > 0 && (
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
    const { box, text } = view;
    const width = Math.min(box.w - PACE_YI_PX, PACE_TEXT_MAX_PX);
    return (
      <div className="nine-sols-pace">
        <Picture view={view} id="ui/spark" className="nine-sols-pace__spark" />
        <Picture view={view} id="ui/parry" className="nine-sols-pace__yi" />
        <div className="nine-sols-pace__text">
          <Comic width={width} size={96} className="nine-sols-pace__figure">
            {clock(pace)}
          </Comic>
          <Label width={width} size={28}>
            {text.t("widget_nine_sols_between_deaths")}
          </Label>
          <Note width={width} size={17} className="nine-sols-pace__note">
            {text.t("widget_nine_sols_pace_note")}
          </Note>
        </div>
      </div>
    );
  },
});

export const NineSolsHoursWidget = nineSolsWidget({
  type: "g_nine_sols_hours",
  read: (data) => amount(data.playtimeSeconds) || null,
  summary: (seconds, { t }) =>
    t("widget_nine_sols_hours_summary", playtimeParts(seconds)),
  render: (seconds, view) => {
    const { box, text } = view;
    return (
      <div className="nine-sols-hours">
        <Backdrop view={view} id="ui/hillside" />
        <Comic
          width={box.w - 48}
          size={150}
          className="nine-sols-hours__figure"
        >
          {playtime(seconds)}
        </Comic>
        <Label width={box.w - 60} size={36} className="nine-sols-hours__label">
          {text.t("widget_nine_sols_hours_played")}
        </Label>
      </div>
    );
  },
});

export const NineSolsLevelWidget = nineSolsWidget({
  type: "g_nine_sols_level",
  read: (data) => amount(data.level) || null,
  summary: (level, { t }) =>
    t("widget_nine_sols_level_summary", { level, max: MAX_LEVEL }),
  render: (level, view) => {
    const { box, text } = view;
    return (
      <div className="nine-sols-level">
        <span className="nine-sols-level__art">
          {" "}
          <Picture
            view={view}
            id="ui/flame"
            className="nine-sols-level__flame"
          />
          <Comic
            width={box.w - 40}
            size={124}
            className="nine-sols-level__figure"
          >
            {text.number(level)}
          </Comic>
        </span>
        <span className="nine-sols-level__bar">
          {LEVELS.map((step) => (
            <i key={step} className={step <= level ? "is-lit" : undefined} />
          ))}
        </span>
        <Label width={box.w - 32} size={27} className="nine-sols-level__label">
          {text.t("widget_nine_sols_level_of", { max: MAX_LEVEL })}
        </Label>
      </div>
    );
  },
});

const countOf = (value: unknown, table: Parameters<typeof ownedOf>[1]) => ({
  total: ownedOf(value, table)?.total ?? 0,
  all: table.length,
});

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
  render: ({ seconds, deaths, level, bosses, jades }, view) => {
    const { box } = view;
    const { t, number } = view.text;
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
  },
});
