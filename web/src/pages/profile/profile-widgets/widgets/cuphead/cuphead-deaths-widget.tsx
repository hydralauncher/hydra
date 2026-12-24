import type { CSSProperties } from "react";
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
import { CupImg, CupMini } from "./cuphead-parts";
import { CupCard, type Patch } from "./cuphead-sheet";
import { deathBoss, readBossSetting } from "./cuphead-bosses";
import { readDeaths } from "./cuphead-data";
import {
  CUPHEAD_BASE_BOSSES,
  CUPHEAD_BASE_ISLES,
  levelOf,
} from "./cuphead-tables";
import type { CupheadDeaths, CupheadPlayer } from "./cuphead-types";
import "./cuphead-deaths.scss";

const LINE_START = 6.8;
const LINE_END = 93.5;
const FLAG_PATCH: Patch = { from: [452, 330, 40, 80], to: [498, 330] };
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

const onLine = (fraction: number) =>
  LINE_START + (LINE_END - LINE_START) * fraction;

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

const runnerId = (mugman: boolean) => (mugman ? "dc_run_mm" : "dc_run_ch");

function Runner({
  art,
  mugman,
  left,
  done,
}: Readonly<{
  art: GameArt;
  mugman: boolean;
  left: number;
  done: boolean;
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
      className={cn("cup-death-runner", { "cup-death-runner--done": done })}
      style={style}
    />
  );
}

interface DeathProps {
  view: CupheadView;
  deaths: CupheadDeaths;
  boss: string;
}

function DeathFace({ view, boss }: Readonly<Omit<DeathProps, "deaths">>) {
  return (
    <img
      key={boss}
      className="cup-death-face"
      src={cupheadArt(view.art, `dm/${boss}`)}
      alt=""
      draggable={false}
      style={
        {
          "--cup-face": (FACE_WIDTH[boss] ?? DEFAULT_FACE) / DEFAULT_FACE,
        } as CSSProperties
      }
    />
  );
}

function DeathQuote({ view, boss }: Readonly<Omit<DeathProps, "deaths">>) {
  const quote = view.text.quote(boss);
  return (
    <div className="cup-death-quote">{quote && `\u201c${quote}\u201d`}</div>
  );
}

function DeathTrack({ view, deaths }: Readonly<Omit<DeathProps, "boss">>) {
  const seen = useCupheadSeen();
  const { art } = view;
  const progress = progressOf(deaths);
  const position = seen ? onLine(progress.fraction) : LINE_START;
  const who = deaths.mugman ? "mm" : "ch";

  return (
    <div className="cup-death-track">
      <CupImg art={art} id="dc_line" className="cup-death-line" />
      <span
        aria-hidden="true"
        className="cup-death-flag"
        style={{ backgroundImage: `url("${cupheadArt(art, "dc_bg")}")` }}
      />
      {progress.ticks.map((tick) => (
        <i
          key={tick}
          className="cup-death-tick"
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
        done={progress.full && seen}
      />
      {progress.full && (
        <span
          className={cn("cup-death-front", `cup-death-front--${who}`)}
          style={{
            backgroundImage: `url("${cupheadArt(art, `dc_front_${who}`)}")`,
          }}
        />
      )}
      <span
        className={cn("cup-death-pct", {
          "cup-death-pct--full": progress.full,
        })}
        style={{ left: `${position}%` }}
      >
        {Math.round(progress.fraction * 100)}%
      </span>
    </div>
  );
}

function DeathMenu({ view, deaths }: Readonly<Omit<DeathProps, "boss">>) {
  const { t } = useTranslation("user_profile");
  const { text } = view;
  const player = deaths.players[0] ?? NO_PLAYER;
  const progress = progressOf(deaths);
  const parries = deaths.parries ?? player.parries;
  return (
    <div className="cup-death-menu">
      <span className="cup-death-menu__red">
        {text.number(player.deaths)}{" "}
        {t("widget_cup_deaths", { count: player.deaths })}
      </span>
      <span>
        {text.number(parries)} {t("widget_cup_parries", { count: parries })}
      </span>
      <span>
        {progress.done}/{progress.total} {t("widget_cup_bosses")}
      </span>
    </div>
  );
}

function DeathMini({ view, deaths, boss }: Readonly<DeathProps>) {
  const { t } = useTranslation("user_profile");
  const { art, text } = view;
  const player = deaths.players[0] ?? NO_PLAYER;
  const progress = progressOf(deaths);
  const parries = deaths.parries ?? player.parries;

  return (
    <CupMini
      art={art}
      media={
        <img
          className="cup-death-mini-face"
          src={cupheadArt(art, `dm/${boss}`)}
          alt=""
          draggable={false}
        />
      }
      value={text.number(player.deaths)}
      caption={t("widget_cup_deaths", { count: player.deaths })}
      tone="red"
      tip={
        <span className="cup-tp">
          <b>{text.level(boss)}</b>
          <em>
            {text.number(parries)} {t("widget_cup_parries", { count: parries })}{" "}
            · {progress.done}/{progress.total} {t("widget_cup_bosses")}
          </em>
          {text.quote(boss)}
        </span>
      }
    />
  );
}

function CupDeathsView(view: Readonly<CupheadView>) {
  const { t } = useTranslation("user_profile");
  const seen = useCupheadSeen();
  const { art, text, size } = view;
  const deaths = readDeaths(view.data);
  const boss = deathBoss(deaths.levels, readBossSetting(view.settings));

  if (size.w < 2) return <DeathMini view={view} deaths={deaths} boss={boss} />;

  const face = <DeathFace view={view} boss={boss} />;
  const quote = <DeathQuote view={view} boss={boss} />;
  const track = <DeathTrack view={view} deaths={deaths} />;
  const menu = <DeathMenu view={view} deaths={deaths} />;
  const { deaths: fallen } = deaths.players[0] ?? NO_PLAYER;

  let layout: { variant: string; design: [number, number] };
  if (size.h >= 3) layout = { variant: "card", design: [440, 420] };
  else if (size.h >= 2) layout = { variant: "wide", design: [480, 280] };
  else layout = { variant: "strip", design: [480, 104] };

  return (
    <div
      className={cn("cup-death", { "cup-death--seen": seen })}
      role="img"
      aria-label={`${[text.level(boss), text.quote(boss)].filter(Boolean).join(": ")}. ${text.number(fallen)} ${t("widget_cup_deaths", { count: fallen })}`}
    >
      <CupCard
        art={art}
        sheet="death"
        design={layout.design}
        patch={FLAG_PATCH}
        className={`cup-death-${layout.variant}`}
      >
        {face}
        {quote}
        {size.h >= 2 && track}
        {menu}
      </CupCard>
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
