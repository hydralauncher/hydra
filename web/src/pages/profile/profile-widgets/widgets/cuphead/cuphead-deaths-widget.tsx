import type { CSSProperties, ReactNode } from "react";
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
import { CupImg, CupMini, CupPaper, type PaperSlice } from "./cuphead-parts";
import { deathBoss, readBossSetting } from "./cuphead-bosses";
import { readDeaths } from "./cuphead-data";
import {
  CUPHEAD_BASE_BOSSES,
  CUPHEAD_BASE_ISLES,
  levelOf,
} from "./cuphead-tables";
import type { CupheadDeaths, CupheadPlayer } from "./cuphead-types";
import "./cuphead-deaths.scss";

const LINE_START = 14.5;
const LINE_END = 83.5;
const DEFAULT_FACE = 37.14;
const FACE_WIDTH: Readonly<Record<string, number>> = {
  baroness_von_bon_bon: 39.16,
  djimmi_the_great: 39.83,
  grim_matchstick: 42.86,
  wally_warbles: 40.34,
  the_devil: 44.03,
  mortimer_freeze: 37.98,
};
const WIDE_HEIGHT = 345;
const WIDE_SLICES: readonly PaperSlice[] = [
  { from: 0, height: 180, at: 0 },
  { from: 336, height: 110, at: 136 },
  { from: 555, height: 113, at: 232 },
];
const STRIP_HEIGHT = 164;
const STRIP_SLICES: readonly PaperSlice[] = [
  { from: 0, height: 146, at: 0 },
  { from: 620, height: 48, at: 116 },
];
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
  return (
    <div className="cup-death-quote">
      {`\u201c${view.text.quote(boss) ?? ""}\u201d`}
    </div>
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
  return (
    <div className="cup-death-menu">
      <span className="cup-death-menu__red">
        {text.number(player.deaths)} {t("widget_cup_deaths")}
      </span>
      <span>
        {text.number(player.parries)} {t("widget_cup_parries")}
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
      caption={t("widget_cup_deaths")}
      tone="red"
      tip={
        <span className="cup-tp">
          <b>{text.level(boss)}</b>
          <em>
            {text.number(player.parries)} {t("widget_cup_parries")} ·{" "}
            {progress.done}/{progress.total} {t("widget_cup_bosses")}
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
  const deathCount = text.number((deaths.players[0] ?? NO_PLAYER).deaths);

  let card: ReactNode;
  if (size.h >= 3) {
    card = (
      <div
        className="cup-death-card"
        style={{ backgroundImage: `url("${cupheadArt(art, "dc_bg")}")` }}
      >
        {face}
        {quote}
        {track}
        {menu}
      </div>
    );
  } else if (size.h >= 2) {
    card = (
      <CupPaper
        art={art}
        id="dc_bg"
        height={WIDE_HEIGHT}
        slices={WIDE_SLICES}
        className="cup-death-wide"
      >
        {face}
        {quote}
        {track}
        {menu}
      </CupPaper>
    );
  } else {
    card = (
      <CupPaper
        art={art}
        id="dc_bg"
        height={STRIP_HEIGHT}
        slices={STRIP_SLICES}
        className="cup-death-strip"
      >
        {face}
        {quote}
        {menu}
      </CupPaper>
    );
  }

  return (
    <div
      className={cn("cup-death", { "cup-death--seen": seen })}
      role="img"
      aria-label={`${text.level(boss)}: ${text.quote(boss) ?? ""}. ${deathCount} ${t("widget_cup_deaths")}`}
    >
      {card}
    </div>
  );
}

export function CupDeathsWidget(props: Readonly<WidgetProps>) {
  return (
    <CupheadWidget
      {...props}
      type="g_cup_deaths"
      backdrop={({ size }) => (size.w >= 2 ? "dc_bg" : "card_pause")}
      render={(view) => <CupDeathsView {...view} />}
    />
  );
}
