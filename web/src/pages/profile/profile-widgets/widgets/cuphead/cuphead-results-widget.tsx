import { useEffect, useState, type CSSProperties, type ReactNode } from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import type { WidgetProps } from "../widget-props";
import type { GameArt } from "../slot-game/game-art";
import { readResults } from "./cuphead-data";
import {
  CUPHEAD_DLC_ISLE,
  CUPHEAD_GRADE_LABEL,
  CUPHEAD_ISLES,
  CUPHEAD_MINI_BOSSES,
  formatTime,
  gradeRank,
  levelOf,
} from "./cuphead-tables";
import type {
  CupheadDifficulty,
  CupheadGrade,
  CupheadLevel,
  CupheadLevels,
} from "./cuphead-types";
import type { CupheadText } from "./cuphead-text";
import {
  CupheadWidget,
  useCupheadSeen,
  type CupheadView,
} from "./cuphead-widget";
import "./cuphead-results.scss";

const GRADE_DELAY_S = 0.9;
const STAR_DELAY_S = 0.7;
const STAR_STEP_S = 0.3;

const ALL_BOSSES = CUPHEAD_ISLES.flatMap((isle) => isle.bosses);
const BASE_BOSSES = CUPHEAD_ISLES.slice(0, 4).flatMap((isle) => isle.bosses);
const DLC_BOSSES = CUPHEAD_ISLES[4].bosses;

const bossTotal = (levels: CupheadLevels) =>
  DLC_BOSSES.some((id) => levels[id]?.played)
    ? ALL_BOSSES.length
    : BASE_BOSSES.length;
const A_MINUS = gradeRank("a_minus");
const STARS: Readonly<Record<CupheadDifficulty, number>> = {
  simple: 1,
  regular: 2,
  expert: 3,
};
const TALLY_MS = 600;

const cssUrl = (art: GameArt, id: string) => `url("${art.src(id) ?? ""}")`;

const reducedMotion = () =>
  typeof window !== "undefined" &&
  window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;

const gradeLabel = (grade: CupheadGrade | null) =>
  grade ? CUPHEAD_GRADE_LABEL[grade] : "–";

const sortedBest = (levels: CupheadLevels) =>
  ALL_BOSSES.filter((id) => levelOf(levels, id).completed).sort((a, b) => {
    const left = levelOf(levels, a);
    const right = levelOf(levels, b);
    return (
      gradeRank(right.grade) - gradeRank(left.grade) ||
      (left.timeMs ?? Infinity) - (right.timeMs ?? Infinity)
    );
  });

function Grade({ grade }: Readonly<{ grade: CupheadGrade | null }>) {
  const label = gradeLabel(grade);
  if (!grade || !label.endsWith("+")) return <>{label}</>;
  return (
    <>
      {label.slice(0, -1)}
      <span className="cup-res-pl">+</span>
    </>
  );
}

interface MugProps {
  art: GameArt;
  id: string;
  off?: boolean;
  className?: string;
}

function Mug({ art, id, off = false, className }: Readonly<MugProps>) {
  const src = art.src(`m/${id}`);
  const classes = cn("cup-res-mug", className, { "cup-res-mug--off": off });
  if (!src) return <span className={classes} aria-hidden="true" />;
  return <img className={classes} src={src} alt="" draggable={false} />;
}

interface FightTipProps {
  id: string;
  level: CupheadLevel;
  text: CupheadText;
}

function FightTip({ id, level, text }: Readonly<FightTipProps>) {
  const { t } = useTranslation("user_profile");
  if (!level.completed) {
    return (
      <span className="cup-tp">
        <b>{text.level(id)}</b>
        <em>{t("widget_cup_not_beaten")}</em>
      </span>
    );
  }
  return (
    <span className="cup-tp">
      <b>{text.level(id)}</b>
      <em>
        {text.game("grade")} {gradeLabel(level.grade)} ·{" "}
        {formatTime(level.timeMs)}
      </em>
      {level.difficulty ? text.game(level.difficulty) : null}
    </span>
  );
}

function useTally(target: number, seen: boolean, resetKey: string) {
  const [value, setValue] = useState(target);

  useEffect(() => {
    if (!seen || !target || reducedMotion()) {
      setValue(target);
      return;
    }
    const start = performance.now();
    let frame = 0;
    const step = (now: number) => {
      const progress = Math.min(1, (now - start) / TALLY_MS);
      setValue(Math.max(1000, target * progress));
      if (progress < 1) frame = requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  }, [target, seen, resetKey]);

  return value;
}

interface BoardProps {
  id: string;
  level: CupheadLevel;
  mugman: boolean;
  seen: boolean;
  text: CupheadText;
  art: GameArt;
}

function Board({ id, level, mugman, seen, text, art }: Readonly<BoardProps>) {
  const stars = level.difficulty ? STARS[level.difficulty] : 0;
  const shown = useTally(level.timeMs ?? 0, seen, id);
  const gradeDelay = {
    "--d": `${(GRADE_DELAY_S + stars * STAR_STEP_S).toFixed(2)}s`,
  };
  return (
    <>
      <div className="cup-res-bn">{text.level(id)}</div>
      <div className="cup-res-bd">
        <img
          className="cup-res-nmi"
          src={art.src(mugman ? "rs_name_mm" : "rs_name_ch") ?? ""}
          alt={mugman ? "Mugman" : "Cuphead"}
          draggable={false}
        />
        <img
          className="cup-res-hr"
          src={art.src("rs_line") ?? ""}
          alt=""
          draggable={false}
        />
        <div className="cup-res-row">
          <span>{text.game("time")}</span>
          <i />
          <b>{formatTime(level.timeMs ? shown : null)}</b>
        </div>
        <div className="cup-res-row">
          <span>{text.game("skill")}</span>
          <i />
          <b>
            <span className="cup-res-sr">{`${stars}/3`}</span>
            {[0, 1, 2].map((index) => (
              <span
                key={index}
                aria-hidden="true"
                className={cn("cup-res-st", {
                  "cup-res-st--no": index >= stars,
                })}
                style={
                  {
                    "--d": `${(STAR_DELAY_S + index * STAR_STEP_S).toFixed(2)}s`,
                  } as CSSProperties
                }
              />
            ))}
          </b>
        </div>
        <img
          className="cup-res-hr"
          src={art.src("rs_line") ?? ""}
          alt=""
          draggable={false}
        />
        <div className="cup-res-gr">
          <span>{text.game("grade")}</span>
          <b className="cup-res-g" style={gradeDelay as CSSProperties}>
            <span>
              <Grade grade={level.grade} />
            </span>
            <i className="cup-res-cir" />
          </b>
        </div>
      </div>
    </>
  );
}

function Screen({ view }: Readonly<{ view: CupheadView }>) {
  const { t } = useTranslation("user_profile");
  const { art, text, data } = view;
  const seen = useCupheadSeen();
  const { levels, mugman } = readResults(data);
  const beaten = sortedBest(levels);
  const [picked, setPicked] = useState<string | null>(null);
  const selected = picked && beaten.includes(picked) ? picked : beaten[0];

  const vars = {
    "--rs-bg": cssUrl(art, "rs_bg"),
    "--rs-ti": cssUrl(art, text.lang === "pt" ? "rs_title_pt" : "rs_title_en"),
    "--rs-who": cssUrl(art, mugman ? "rs_mm" : "rs_ch"),
    "--rs-board": cssUrl(art, "rs_board"),
    "--rs-star0": cssUrl(art, "rs_star0"),
    "--rs-star-ap": cssUrl(art, "rs_star_ap"),
    "--rs-circle": cssUrl(art, "rs_circle"),
  } as CSSProperties;

  return (
    <div className="cup-res-col" style={vars}>
      <div
        className={cn("cup-res-screen", { "cup-res-screen--seen": seen })}
        role="img"
        aria-label={text.game("results")}
      >
        <span
          className={cn("cup-res-ti", { "cup-res-ti--pt": text.lang === "pt" })}
        />
        <span
          className={cn(
            "cup-res-who",
            mugman ? "cup-res-who--m" : "cup-res-who--c"
          )}
        />
        {selected ? (
          <Board
            key={selected}
            id={selected}
            level={levelOf(levels, selected)}
            mugman={mugman}
            seen={seen}
            text={text}
            art={art}
          />
        ) : (
          <div className="cup-res-none">{t("widget_cup_no_boss_beaten")}</div>
        )}
      </div>
      <div className="cup-res-pickbox">
        <div className="cup-res-cap">
          {t("widget_cup_bosses_beaten", {
            count: beaten.length,
            total: bossTotal(levels),
          })}
        </div>
        <div className="cup-res-pick">
          {beaten.map((id) => (
            <button
              key={id}
              type="button"
              className="cup-tw cup-res-pk"
              aria-pressed={id === selected}
              aria-label={text.level(id)}
              onClick={() => setPicked(id)}
            >
              <Mug art={art} id={id} />
              <FightTip id={id} level={levelOf(levels, id)} text={text} />
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}

interface BossCellProps {
  id: string;
  run: boolean;
  index: number;
  levels: CupheadLevels;
  text: CupheadText;
  art: GameArt;
}

function BossCell({
  id,
  run,
  index,
  levels,
  text,
  art,
}: Readonly<BossCellProps>) {
  const level = levelOf(levels, id);
  const rank = gradeRank(level.grade);
  let tone = "";
  if (level.grade === "s" || level.grade === "p") tone = "cup-res-g2--s";
  else if (rank >= A_MINUS) tone = "cup-res-g2--a";
  return (
    <button
      type="button"
      className={cn("cup-tw cup-res-bs", { "cup-res-bs--rg": run })}
      style={{ "--i": index } as CSSProperties}
    >
      <Mug art={art} id={id} off={!level.completed} />
      <span className={cn("cup-res-g2", tone)}>
        {level.completed && level.grade ? <Grade grade={level.grade} /> : ""}
      </span>
      <FightTip id={id} level={level} text={text} />
    </button>
  );
}

interface IsleRow {
  id: string;
  name: string;
  bosses: readonly string[];
  runs: readonly string[];
  bossesDone: number;
  runsDone: number;
  aCount: number;
  hell: boolean;
}

function Isles({ view }: Readonly<{ view: CupheadView }>) {
  const { t } = useTranslation("user_profile");
  const { art, text, data } = view;
  const seen = useCupheadSeen();
  const { levels } = readResults(data);

  const hasDlc = CUPHEAD_DLC_ISLE.bosses.some((id) => {
    const level = levelOf(levels, id);
    return level.played || level.completed;
  });

  const rows: IsleRow[] = CUPHEAD_ISLES.filter(
    (isle) => hasDlc || isle.id !== CUPHEAD_DLC_ISLE.id
  ).map((isle) => ({
    id: isle.id,
    name: text.game(isle.world),
    bosses: isle.bosses,
    runs: isle.runs,
    bossesDone: isle.bosses.filter((id) => levelOf(levels, id).completed)
      .length,
    runsDone: isle.runs.filter((id) => levelOf(levels, id).completed).length,
    aCount: isle.bosses.filter(
      (id) =>
        levelOf(levels, id).completed &&
        gradeRank(levelOf(levels, id).grade) >= A_MINUS
    ).length,
    hell: isle.id === "inkwell_hell",
  }));

  const totals = rows.reduce(
    (sum, row) => ({
      bosses: sum.bosses + row.bosses.length,
      done: sum.done + row.bossesDone,
      a: sum.a + row.aCount,
      runs: sum.runs + row.runs.length,
      runsDone: sum.runsDone + row.runsDone,
    }),
    { bosses: 0, done: 0, a: 0, runs: 0, runsDone: 0 }
  );
  const minisDone = CUPHEAD_MINI_BOSSES.filter(
    (id) => levelOf(levels, id).completed
  ).length;

  const vars = { "--rs-chalk": cssUrl(art, "chalk") } as CSSProperties;

  let order = 0;
  const nextIndex = () => order++;

  return (
    <div className={cn("cup-isles", { "cup-isles--seen": seen })} style={vars}>
      <div className="cup-isles-body">
        {rows.map((row, rowIndex) => {
          const complete =
            row.bossesDone === row.bosses.length &&
            row.runsDone === row.runs.length;
          const progress =
            (row.bossesDone + row.runsDone) /
            Math.max(1, row.bosses.length + row.runs.length);
          let minis: ReactNode = null;
          if (row.hell) {
            minis = (
              <>
                <span className="cup-isles-dv" />
                <span className="cup-isles-mini">
                  <span className="cup-isles-minis">
                    {CUPHEAD_MINI_BOSSES.map((id) => {
                      const level = levelOf(levels, id);
                      return (
                        <button
                          key={id}
                          type="button"
                          className="cup-tw cup-isles-mb"
                          style={{ "--i": nextIndex() } as CSSProperties}
                        >
                          <Mug art={art} id={id} off={!level.completed} />
                          <span className="cup-tp">
                            <b>{text.level(id)}</b>
                            <em>
                              {level.completed
                                ? "✓"
                                : t("widget_cup_not_beaten")}
                            </em>
                          </span>
                        </button>
                      );
                    })}
                  </span>
                  <span className="cup-isles-lb">
                    {t("widget_cup_casino")} · {minisDone}/
                    {CUPHEAD_MINI_BOSSES.length}
                  </span>
                </span>
              </>
            );
          }
          return (
            <div
              key={row.id}
              className="cup-isles-isl"
              style={{ "--r": rowIndex } as CSSProperties}
            >
              <div className="cup-isles-rb">
                <span className="cup-isles-nm">{row.name}</span>
                <span className="cup-isles-ct">
                  {row.bossesDone}/{row.bosses.length}
                  {complete && <i className="cup-isles-ok">✓</i>}
                </span>
              </div>
              <div className="cup-isles-ms">
                {row.bosses.map((id) => (
                  <BossCell
                    key={id}
                    id={id}
                    run={false}
                    index={nextIndex()}
                    levels={levels}
                    text={text}
                    art={art}
                  />
                ))}
                {row.runs.length > 0 && <span className="cup-isles-dv" />}
                {row.runs.map((id) => (
                  <BossCell
                    key={id}
                    id={id}
                    run
                    index={nextIndex()}
                    levels={levels}
                    text={text}
                    art={art}
                  />
                ))}
                {minis}
              </div>
              <div className="cup-isles-pb">
                <b
                  className={cn({ "cup-isles-full": progress >= 1 })}
                  style={{ width: `${progress * 100}%` }}
                />
              </div>
            </div>
          );
        })}
      </div>
      <div className="cup-isles-tot">
        <div>
          <div className="cup-isles-v">
            {totals.done}
            <small>/{totals.bosses}</small>
          </div>
          <div className="cup-isles-tl">{t("widget_cup_bosses")}</div>
        </div>
        <div>
          <div className="cup-isles-v">{totals.a}</div>
          <div className="cup-isles-tl">{t("widget_cup_a_or_better")}</div>
        </div>
        <div>
          <div className="cup-isles-v">
            {totals.runsDone}
            <small>/{totals.runs}</small>
          </div>
          <div className="cup-isles-tl">{t("widget_cup_run_n_gun")}</div>
        </div>
      </div>
    </div>
  );
}

function Best({ view }: Readonly<{ view: CupheadView }>) {
  const { t } = useTranslation("user_profile");
  const { art, text, data } = view;
  const seen = useCupheadSeen();
  const { levels } = readResults(data);
  const best = sortedBest(levels)[0];
  const level = best ? levelOf(levels, best) : null;
  const high = level?.grade === "s" || level?.grade === "p";

  return (
    <button
      type="button"
      className={cn("cup-tw cup-best", { "cup-best--seen": seen })}
    >
      {best && level ? (
        <>
          <Mug art={art} id={best} className="cup-best-mug" />
          <span className="cup-best-side">
            <span className="cup-best-lb">{text.game("topgrade")}</span>
            <span className={cn("cup-best-g", { "cup-best-g--s": high })}>
              <Grade grade={level.grade} />
            </span>
            <span className="cup-best-nm">{text.level(best)}</span>
          </span>
          <FightTip id={best} level={level} text={text} />
        </>
      ) : (
        <>
          <span className="cup-best-g">–</span>
          <span className="cup-best-nm">{t("widget_cup_not_beaten")}</span>
        </>
      )}
    </button>
  );
}

function CupResultsView(view: Readonly<CupheadView>) {
  const { size } = view;
  let body: ReactNode;
  if (size.h >= 4) body = <Isles view={view} />;
  else if (size.h >= 3 || size.w >= 2) body = <Screen view={view} />;
  else body = <Best view={view} />;
  return (
    <div className="cup-res-root" data-size={`${size.w}x${size.h}`}>
      {body}
    </div>
  );
}

export function CupResultsWidget(props: Readonly<WidgetProps>) {
  return (
    <CupheadWidget
      {...props}
      type="g_cup_results"
      render={(view) => <CupResultsView {...view} />}
    />
  );
}
