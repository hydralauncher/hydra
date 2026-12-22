import { useState, type CSSProperties } from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import type { WidgetProps } from "../widget-props";
import type { GameArt } from "../slot-game/game-art";
import {
  CupheadWidget,
  cupheadArt,
  useCupheadSeen,
  type CupheadView,
} from "./cuphead-widget";
import { CupImg } from "./cuphead-parts";
import { readDeaths } from "./cuphead-data";
import {
  CUPHEAD_BASE_BOSSES,
  CUPHEAD_BASE_ISLES,
  CUPHEAD_ISLES,
  gradeRank,
  levelOf,
} from "./cuphead-tables";
import type { CupheadDeaths, CupheadPlayer } from "./cuphead-types";
import "./cuphead-deaths.scss";

const LINE_START = 14.5;
const LINE_END = 83.5;
const LINE_LEFT = 9.75;
const LINE_WIDTH = 79.66;
const LINE_FROM = ((LINE_START - LINE_LEFT) / LINE_WIDTH) * 100;
const LINE_SPAN = ((LINE_END - LINE_START) / LINE_WIDTH) * 100;
const DEFAULT_FACE = 37.14;
const FACE_WIDTH: Readonly<Record<string, number>> = {
  baroness_von_bon_bon: 39.16,
  djimmi_the_great: 39.83,
  grim_matchstick: 42.86,
  wally_warbles: 40.34,
  the_devil: 44.03,
  mortimer_freeze: 37.98,
};
const NO_PLAYER: CupheadPlayer = { deaths: 0, parries: 0 };

const onCard = (fraction: number) =>
  LINE_START + (LINE_END - LINE_START) * fraction;
const onLine = (fraction: number) => LINE_FROM + LINE_SPAN * fraction;

interface Progress {
  done: number;
  total: number;
  fraction: number;
  full: boolean;
  ticks: number[];
}

const progressOf = (deaths: CupheadDeaths): Progress => {
  const total = CUPHEAD_BASE_BOSSES.length;
  const done = CUPHEAD_BASE_BOSSES.filter(
    (key) => levelOf(deaths.levels, key).completed
  ).length;
  let running = 0;
  const ticks = CUPHEAD_BASE_ISLES.slice(0, 3).map((isle) => {
    running += isle.bosses.length;
    return running / total;
  });
  return { done, total, fraction: done / total, full: done === total, ticks };
};

const bossPool = (deaths: CupheadDeaths) => {
  const dlc = CUPHEAD_ISLES.at(-1);
  const hasDlc =
    dlc?.bosses.some((key) => levelOf(deaths.levels, key).played) ?? false;
  return (hasDlc ? CUPHEAD_ISLES : CUPHEAD_BASE_ISLES).flatMap(
    (isle) => isle.bosses
  );
};

const featuredBoss = (deaths: CupheadDeaths, pool: readonly string[]) => {
  const beaten = (key: string) => levelOf(deaths.levels, key).completed;
  const open =
    CUPHEAD_BASE_BOSSES.find((key) => !beaten(key)) ??
    pool.find((key) => !beaten(key));
  if (open) return open;
  const best = [...pool].sort(
    (a, b) =>
      gradeRank(levelOf(deaths.levels, a).grade) -
      gradeRank(levelOf(deaths.levels, b).grade)
  );
  return best[0] ?? CUPHEAD_BASE_BOSSES[0];
};

const isleOf = (boss: string) =>
  CUPHEAD_ISLES.find((isle) => isle.bosses.includes(boss)) ?? CUPHEAD_ISLES[0];

const runnerId = (mugman: boolean) => (mugman ? "dc_run_mm" : "dc_run_ch");

function Runner({
  art,
  mugman,
  left,
  done,
  className,
}: Readonly<{
  art: GameArt;
  mugman: boolean;
  left: number;
  done: boolean;
  className: string;
}>) {
  const id = runnerId(mugman);
  const item = art.item(id);
  const src = art.src(id);
  if (!item || !src) return null;
  const style: CSSProperties = {
    left: `${left}%`,
    aspectRatio: `${item.frameW ?? item.w} / ${item.h}`,
    backgroundImage: `url("${src}")`,
  };
  return (
    <span
      aria-hidden="true"
      className={cn(className, { "cup-death-runner--done": done })}
      style={style}
    />
  );
}

function DeathCard({
  view,
  deaths,
}: Readonly<{ view: CupheadView; deaths: CupheadDeaths }>) {
  const { t } = useTranslation("user_profile");
  const seen = useCupheadSeen();
  const { art, text } = view;
  const [chosen, setChosen] = useState<string | null>(null);
  const pool = bossPool(deaths);
  const boss =
    chosen && pool.includes(chosen) ? chosen : featuredBoss(deaths, pool);
  const quote = text.quote(boss) ?? "";
  const player = deaths.players[0] ?? NO_PLAYER;
  const progress = progressOf(deaths);
  const percent = Math.round(progress.fraction * 100);
  const target = onCard(progress.fraction);
  const position = seen ? target : LINE_START;
  const who = deaths.mugman ? "mm" : "ch";
  const picker = isleOf(boss).bosses;
  const bg = cupheadArt(art, "dc_bg");
  const frontArt = cupheadArt(art, `dc_front_${who}`);

  return (
    <div className="cup-death-wrap">
      <div
        className={cn("cup-death-card", { "cup-death-card--seen": seen })}
        style={{ backgroundImage: `url("${bg}")` }}
        role="img"
        aria-label={`${text.level(boss)}: ${quote}. ${text.number(player.deaths)} ${t("widget_cup_deaths")}`}
      >
        <img
          key={chosen ?? "start"}
          className={cn("cup-death-face", { "cup-death-face--pop": chosen })}
          src={cupheadArt(art, `dm/${boss}`)}
          alt=""
          draggable={false}
          style={{ width: `${FACE_WIDTH[boss] ?? DEFAULT_FACE}%` }}
        />
        <div className="cup-death-quote">{`\u201c${quote}\u201d`}</div>
        <CupImg art={art} id="dc_line" className="cup-death-line" />
        {progress.ticks.map((tick) => (
          <i
            key={tick}
            className="cup-death-tick"
            style={{
              left: `${onCard(tick)}%`,
              backgroundImage: `url("${cupheadArt(art, "dc_tick")}")`,
            }}
          />
        ))}
        <Runner
          art={art}
          mugman={deaths.mugman}
          left={position}
          done={progress.full}
          className="cup-death-runner"
        />
        {progress.full && (
          <span
            className={cn("cup-death-front", `cup-death-front--${who}`)}
            style={{
              backgroundImage: `url("${frontArt}")`,
            }}
          />
        )}
        <span
          className={cn("cup-death-pct", {
            "cup-death-pct--full": progress.full,
          })}
          style={{ left: `${position}%` }}
        >
          <b>{percent}</b>%
        </span>
        <div className="cup-death-menu">
          <span className="cup-death-menu__red">
            <b>{text.number(player.deaths)}</b> {t("widget_cup_deaths")}
          </span>
          <span>
            <b>{text.number(player.parries)}</b> {t("widget_cup_parries")}
          </span>
          <span className="cup-death-menu__small">
            {t("widget_cup_bosses_beaten", {
              count: progress.done,
              total: progress.total,
            })}
          </span>
        </div>
      </div>
      <div className="cup-death-picker">
        {picker.map((key) => (
          <button
            key={key}
            type="button"
            className={cn("cup-tw", "cup-death-pick", {
              "cup-death-pick--on": key === boss,
              "cup-death-pick--off": !levelOf(deaths.levels, key).completed,
            })}
            aria-pressed={key === boss}
            aria-label={text.level(key)}
            onClick={() => setChosen(key)}
          >
            <CupImg art={art} id={`m/${key}`} />
            <span className="cup-tp">
              <b>{text.level(key)}</b>
            </span>
          </button>
        ))}
      </div>
    </div>
  );
}

function DeathVersus({
  view,
  deaths,
}: Readonly<{ view: CupheadView; deaths: CupheadDeaths }>) {
  const { t } = useTranslation("user_profile");
  const seen = useCupheadSeen();
  const { art, text } = view;
  const one = deaths.players[0] ?? NO_PLAYER;
  const two = deaths.players[1] ?? NO_PLAYER;
  const showTwo = two.deaths > 0 || two.parries > 0;
  const max = Math.max(one.deaths, showTwo ? two.deaths : 0, 1);
  const rows = [
    {
      key: "one",
      player: one,
      mugman: deaths.mugman,
      label: t("widget_cup_player_one"),
    },
    ...(showTwo
      ? [
          {
            key: "two",
            player: two,
            mugman: !deaths.mugman,
            label: t("widget_cup_player_two"),
          },
        ]
      : []),
  ];
  const totals = [
    { key: "p1", value: one.parries, label: `1P · ${t("widget_cup_parries")}` },
    ...(showTwo
      ? [
          {
            key: "p2",
            value: two.parries,
            label: `2P · ${t("widget_cup_parries")}`,
          },
        ]
      : []),
    {
      key: "all",
      value: one.deaths + (showTwo ? two.deaths : 0),
      label: t("widget_cup_deaths"),
    },
  ];

  return (
    <div
      className={cn("cup-death-versus", { "cup-death-versus--seen": seen })}
      style={{
        backgroundImage: `url("${cupheadArt(art, "card_blank")}")`,
      }}
    >
      <div className="cup-death-versus__title">{t("widget_cup_deaths")}</div>
      <div className="cup-death-versus__rows">
        {rows.map((row, index) => (
          <div
            key={row.key}
            className="cup-death-versus__row"
            style={{ "--cup-i": index } as CSSProperties}
          >
            <CupImg
              art={art}
              id={row.mugman ? "face_m" : "face_c"}
              className="cup-death-versus__face"
            />
            <div>
              <div className="cup-death-versus__name">
                <span>{row.label}</span>
                <b>{text.number(row.player.deaths)}</b>
              </div>
              <div className="cup-death-versus__track">
                <i
                  className={cn({
                    "cup-death-versus__fill--blue": row.mugman,
                  })}
                  style={{ width: `${(row.player.deaths / max) * 100}%` }}
                />
              </div>
            </div>
          </div>
        ))}
      </div>
      <div
        className="cup-death-versus__totals"
        style={{
          gridTemplateColumns: `repeat(${totals.length}, minmax(0, 1fr))`,
        }}
      >
        {totals.map((item) => (
          <div key={item.key}>
            <div className="cup-death-versus__value">
              {text.number(item.value)}
            </div>
            <div className="cup-death-versus__label">{item.label}</div>
          </div>
        ))}
      </div>
    </div>
  );
}

function DeathStrip({
  view,
  deaths,
}: Readonly<{ view: CupheadView; deaths: CupheadDeaths }>) {
  const { t } = useTranslation("user_profile");
  const seen = useCupheadSeen();
  const { art, text } = view;
  const one = deaths.players[0] ?? NO_PLAYER;
  const progress = progressOf(deaths);
  const percent = Math.round(progress.fraction * 100);
  const position = seen ? onLine(progress.fraction) : onLine(0);

  return (
    <button
      type="button"
      className="cup-tw cup-death-strip"
      aria-label={`${text.number(one.deaths)} ${t("widget_cup_deaths")}`}
    >
      <span className="cup-death-strip__count">
        <b>{text.number(one.deaths)}</b>
        <small>
          {one.deaths === 0
            ? t("widget_cup_no_deaths")
            : t("widget_cup_deaths")}
        </small>
      </span>
      <span className="cup-death-strip__track">
        <span className="cup-death-strip__line">
          <CupImg art={art} id="dc_line" />
          {progress.ticks.map((tick) => (
            <i
              key={tick}
              className="cup-death-strip__tick"
              style={{
                left: `${onLine(tick)}%`,
                backgroundImage: `url("${cupheadArt(art, "dc_tick")}")`,
              }}
            />
          ))}
          <Runner
            art={art}
            mugman={deaths.mugman}
            left={position}
            done={false}
            className="cup-death-strip__runner"
          />
        </span>
        <span className="cup-death-strip__pct">{percent}%</span>
      </span>
      <span className="cup-tp">
        <b>{t("widget_cup_deaths")}</b>
        <em>
          {t("widget_cup_bosses_beaten", {
            count: progress.done,
            total: progress.total,
          })}
        </em>
        {t("widget_cup_parries")}: {text.number(one.parries)}
      </span>
    </button>
  );
}

function DeathMini({
  view,
  deaths,
}: Readonly<{ view: CupheadView; deaths: CupheadDeaths }>) {
  const { t } = useTranslation("user_profile");
  const { art, text } = view;
  const one = deaths.players[0] ?? NO_PLAYER;
  const two = deaths.players[1] ?? NO_PLAYER;
  const showTwo = two.deaths > 0 || two.parries > 0;

  return (
    <button
      type="button"
      className="cup-tw cup-death-mini"
      aria-label={`${text.number(one.deaths)} ${t("widget_cup_deaths")}`}
    >
      <CupImg
        art={art}
        id={deaths.mugman ? "face_m" : "face_c"}
        className="cup-death-mini__face"
      />
      <span className="cup-death-mini__count">
        <b>{text.number(one.deaths)}</b>
        <small>
          {one.deaths === 0
            ? t("widget_cup_no_deaths")
            : t("widget_cup_deaths")}
        </small>
      </span>
      <span className="cup-tp">
        <b>{t("widget_cup_deaths")}</b>
        <em>
          {t("widget_cup_parries")}: {text.number(one.parries)}
        </em>
        {t("widget_cup_player_one")}: {text.number(one.deaths)}
        {showTwo && (
          <>
            <br />
            {t("widget_cup_player_two")}: {text.number(two.deaths)}
          </>
        )}
      </span>
    </button>
  );
}

function CupDeathsView(view: Readonly<CupheadView>) {
  const deaths = readDeaths(view.data);
  const { w, h } = view.size;
  let body = <DeathMini view={view} deaths={deaths} />;
  if (w >= 2 && h >= 4) body = <DeathCard view={view} deaths={deaths} />;
  else if (w >= 2 && h >= 3) body = <DeathVersus view={view} deaths={deaths} />;
  else if (w >= 2) body = <DeathStrip view={view} deaths={deaths} />;
  return (
    <div className="cup-death" data-size={`${w}x${h}`}>
      {body}
    </div>
  );
}

export function CupDeathsWidget(props: Readonly<WidgetProps>) {
  return (
    <CupheadWidget
      {...props}
      type="g_cup_deaths"
      render={(view) => <CupDeathsView {...view} />}
    />
  );
}
