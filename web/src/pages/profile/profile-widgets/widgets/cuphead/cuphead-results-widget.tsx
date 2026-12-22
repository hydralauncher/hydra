import { useEffect, useState, type CSSProperties, type ReactNode } from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import type { WidgetProps } from "../widget-props";
import type { GameArt } from "../slot-game/game-art";
import { shownIsles, readBossSetting, resultBoss } from "./cuphead-bosses";
import { readResults } from "./cuphead-data";
import { CupMini, CupMug, CupGrade } from "./cuphead-parts";
import { CupCard, CupStage, useBoxSize } from "./cuphead-sheet";
import {
  CUPHEAD_BASE_BOSSES,
  CUPHEAD_MINI_BOSSES,
  formatTime,
  gradeRank,
  levelOf,
} from "./cuphead-tables";
import type {
  CupheadDifficulty,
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

const A_MINUS = gradeRank("a_minus");
const STARS: Readonly<Record<CupheadDifficulty, number>> = {
  simple: 1,
  regular: 2,
  expert: 3,
};
const TALLY_MS = 600;
const SCREEN_DESIGNS = {
  wide: [620, 388],
  tall: [608, 536],
  portrait: [440, 590],
} as const;
const WIDE_RATIO = 1.35;
const PORTRAIT_RATIO = 0.85;

const screenShape = (width: number, height: number) => {
  if (width >= height * WIDE_RATIO) return "wide";
  return width >= height * PORTRAIT_RATIO ? "tall" : "portrait";
};

const cssUrl = (art: GameArt, id: string) => `url("${art.src(id) ?? ""}")`;

const reducedMotion = () =>
  typeof window !== "undefined" &&
  window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;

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
        {text.game("grade")} <CupGrade grade={level.grade} /> ·{" "}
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
              <CupGrade grade={level.grade} />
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
  const selected = resultBoss(levels, readBossSetting(view.settings));
  const [ref, size] = useBoxSize();
  const shape = screenShape(size.width, size.height);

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
    <div
      ref={ref}
      className={cn("cup-res-screen", `cup-res-screen--${shape}`, {
        "cup-res-screen--seen": seen,
      })}
      style={vars}
      role="img"
      aria-label={text.game("results")}
    >
      <CupStage
        area={{ left: 0, top: 0, width: size.width, height: size.height }}
        design={SCREEN_DESIGNS[shape]}
        className="cup-res-stage"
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
      </CupStage>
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
      <CupMug art={art} id={id} off={!level.completed} />
      <span className={cn("cup-res-g2", tone)}>
        {level.completed && level.grade ? <CupGrade grade={level.grade} /> : ""}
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

  const rows: IsleRow[] = shownIsles(levels).map((isle) => ({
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
    <CupCard
      art={art}
      sheet="blank"
      design={[440, rows.length > 4 ? 815 : 668]}
      className={cn("cup-isles", { "cup-isles--seen": seen })}
    >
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
                {CUPHEAD_MINI_BOSSES.map((id) => {
                  const level = levelOf(levels, id);
                  return (
                    <button
                      key={id}
                      type="button"
                      className="cup-tw cup-isles-mb"
                      style={{ "--i": nextIndex() } as CSSProperties}
                    >
                      <CupMug art={art} id={id} off={!level.completed} />
                      <span className="cup-tp">
                        <b>{text.level(id)}</b>
                        <em>
                          {level.completed ? "✓" : t("widget_cup_not_beaten")}
                        </em>
                      </span>
                    </button>
                  );
                })}
                <span className="cup-label">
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
            style={{ ...vars, "--r": rowIndex } as CSSProperties}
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
      <div className="cup-isles-tot">
        <div>
          <div className="cup-isles-v">
            {totals.done}
            <small>/{totals.bosses}</small>
          </div>
          <div className="cup-label">{t("widget_cup_bosses")}</div>
        </div>
        <div>
          <div className="cup-isles-v">{totals.a}</div>
          <div className="cup-label">{t("widget_cup_a_or_better")}</div>
        </div>
        <div>
          <div className="cup-isles-v">
            {totals.runsDone}
            <small>/{totals.runs}</small>
          </div>
          <div className="cup-label">{t("widget_cup_run_n_gun")}</div>
        </div>
      </div>
    </CupCard>
  );
}

function Best({ view }: Readonly<{ view: CupheadView }>) {
  const { t } = useTranslation("user_profile");
  const { art, text, data } = view;
  const { levels } = readResults(data);
  const boss = resultBoss(levels, readBossSetting(view.settings));
  const id = boss ?? CUPHEAD_BASE_BOSSES[0];
  const level = levelOf(levels, id);
  const high = level.grade === "s" || level.grade === "p";

  return (
    <CupMini
      art={art}
      media={
        <span className="cup-res-mini">
          <CupMug art={art} id={id} off={!boss} />
        </span>
      }
      value={boss ? <CupGrade grade={level.grade} /> : "–"}
      tone={high ? "gold" : "red"}
      caption={boss ? text.level(id) : t("widget_cup_no_boss_beaten")}
      tip={<FightTip id={id} level={level} text={text} />}
    />
  );
}

function CupResultsView(view: Readonly<CupheadView>) {
  const { size } = view;
  if (size.h >= 4) return <Isles view={view} />;
  if (size.w >= 2) return <Screen view={view} />;
  return <Best view={view} />;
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
