import { fitCells } from "../slot-game/cell-grid";
import { delay, Picture } from "../slot-game/stats-parts";
import { amount, ownedOf, readIds } from "./nine-sols-data";
import {
  Backdrop,
  Comic,
  Head,
  Label,
  Note,
  SheetCell,
} from "./nine-sols-parts";
import { nineSolsWidget } from "./nine-sols-widget";

const CELL_STAGGER_SECONDS = 0.03;
const JADE_SHEET = { columns: 7, rows: 4 };
const JADE_CELL = { w: 154, h: 197 };
const JADE_MAX_SCALE = 0.6;
const JADE_NAME_MIN_PX = 92;
const LOADOUT_CELL_MAX_PX = 124;
const MAX_JADE_COST = 3;
const SKILL_SHEET = { columns: 6, rows: 6 };
const SKILL_CELL = { w: 54, h: 54 };
const SIDE_HEAD_MIN_PX = 500;
const JADES_SIDE_MIN_PX = 640;
const MAX_HEALS = 8;
const STARTING_HEALS = 2;
const MAX_PIPE_LEVEL = 8;
const MAX_QI = 5;
const DOSES = Array.from({ length: MAX_HEALS }, (_, index) => index);
const TALISMANS = Array.from({ length: MAX_QI }, (_, index) => index);
const TALISMAN_TILT_DEGREES = 7;
const JADES_LAYOUT = {
  gap: { x: 6, y: 12 },
  side: { headMaxPx: 236, headShare: 0.28, paddingX: 36, paddingY: 32 },
  stack: { paddingX: 24, headHeight: 112 },
};
const LOADOUT_LAYOUT = {
  headMaxPx: 216,
  headShare: 0.26,
  narrowHeadPx: 116,
  paddingX: 34,
  gap: 6,
  cellPadding: 6,
  namedJadeMaxPx: 62,
  unnamedJadeMaxPx: 74,
  pipMaxPx: 16,
  pipGap: 2,
};
const SKILLS_LAYOUT = {
  gap: { x: 3, y: 3 },
  maxScale: 1,
  side: { headShare: 0.35, paddingX: 32, paddingY: 14 },
  stack: { paddingX: 20, headHeight: 104 },
};
const HEALS_LAYOUT = {
  wide: { pipePx: 160, figurePx: 100 },
  narrow: { pipePx: 74, figurePx: 74 },
  paddingX: 34,
  doseMaxPx: 32,
  doseGap: 2,
};
const HEAD_PADDING_X = 32;

const splitClass = (isSide: boolean) =>
  isSide ? "nine-sols-split" : "nine-sols-split nine-sols-split--stack";

export const NineSolsJadesWidget = nineSolsWidget({
  type: "g_nine_sols_jades",
  needsNames: true,
  read: (data, names) => ownedOf(data.ids, names.jades),
  summary: ({ owned, total }, { t }) =>
    t("widget_nine_sols_jades_summary", { total, all: owned.length }),
  render: ({ owned, total }, view) => {
    const { box, text } = view;
    const isSide = box.w >= JADES_SIDE_MIN_PX;
    const { gap, side, stack } = JADES_LAYOUT;
    const headWidth = isSide
      ? Math.min(side.headMaxPx, box.w * side.headShare)
      : box.w - HEAD_PADDING_X;
    const { columns, scale } = fitCells(owned.length, JADE_CELL, gap, {
      w: isSide ? box.w - headWidth - side.paddingX : box.w - stack.paddingX,
      h: box.h - (isSide ? side.paddingY : stack.headHeight),
    });
    const width = JADE_CELL.w * Math.min(scale, JADE_MAX_SCALE);
    return (
      <>
        <Backdrop view={view} id="ui/pattern" className="nine-sols-pattern" />
        <div className={splitClass(isSide)}>
          <Head
            width={headWidth}
            size={168}
            isRow={!isSide}
            figure={text.number(total)}
            label={text.t("widget_nine_sols_of_jades", { all: owned.length })}
          />
          <div
            className="nine-sols-grid"
            style={{
              gap: `${gap.y}px ${gap.x}px`,
              gridTemplateColumns: `repeat(${columns}, max-content)`,
            }}
          >
            {owned.map((isOwned, index) => (
              <SheetCell
                key={index}
                view={view}
                id="sheet/jades"
                {...JADE_SHEET}
                index={index}
                width={width}
                className={isOwned ? "nine-sols-pop" : "nine-sols-missing-jade"}
                style={delay(index * CELL_STAGGER_SECONDS)}
              />
            ))}
          </div>
        </div>
      </>
    );
  },
});

export const NineSolsLoadoutWidget = nineSolsWidget({
  type: "g_nine_sols_loadout",
  needsNames: true,
  read: (data, names) => {
    const ids = readIds(data.ids);
    const jades = names.jades
      .map(([id, name, cost], index) => ({ id, name, cost, index }))
      .filter(({ id }) => ids.has(id))
      .sort((a, b) => b.cost - a.cost);
    const used = jades.reduce((sum, { cost }) => sum + cost, 0);
    const power = amount(data.power);
    return jades.length && power !== null ? { jades, used, power } : null;
  },
  summary: ({ jades, used, power }, { t }) =>
    t("widget_nine_sols_loadout_summary", {
      used,
      all: power,
      jades: jades.map(({ name }) => name).join(", "),
    }),
  render: ({ jades, used, power }, view) => {
    const { box, isWide, text } = view;
    const { gap, cellPadding, pipGap } = LOADOUT_LAYOUT;
    const headWidth = isWide
      ? Math.min(LOADOUT_LAYOUT.headMaxPx, box.w * LOADOUT_LAYOUT.headShare)
      : LOADOUT_LAYOUT.narrowHeadPx;
    const area = box.w - headWidth - LOADOUT_LAYOUT.paddingX;
    const width = Math.min(
      LOADOUT_CELL_MAX_PX,
      (area - gap * (jades.length - 1)) / jades.length
    );
    const hasNames = width >= JADE_NAME_MIN_PX;
    const pipWidth = Math.min(
      LOADOUT_LAYOUT.pipMaxPx,
      (width - cellPadding) / MAX_JADE_COST - pipGap
    );
    const jadeWidth = Math.min(
      hasNames
        ? LOADOUT_LAYOUT.namedJadeMaxPx
        : LOADOUT_LAYOUT.unnamedJadeMaxPx,
      width - cellPadding
    );
    return (
      <div className="nine-sols-split nine-sols-loadout">
        <Head
          width={headWidth}
          size={78}
          figure={`${used}/${power}`}
          label={text.t("widget_nine_sols_jade_power")}
        />
        <div className="nine-sols-loadout__jades" style={{ gap }}>
          {jades.map(({ id, name, cost, index }) => (
            <span
              key={id}
              className="nine-sols-loadout__jade"
              style={{ width }}
            >
              <SheetCell
                view={view}
                id="sheet/jades"
                {...JADE_SHEET}
                index={index}
                width={jadeWidth}
              />
              {hasNames && (
                <Note width={width - cellPadding} size={16}>
                  {name}
                </Note>
              )}
              <span className="nine-sols-loadout__cost">
                {Array.from({ length: cost }, (_, pip) => (
                  <Picture
                    key={pip}
                    view={view}
                    id="ui/pip"
                    style={{ width: pipWidth }}
                  />
                ))}
              </span>
            </span>
          ))}
        </div>
      </div>
    );
  },
});

export const NineSolsSkillsWidget = nineSolsWidget({
  type: "g_nine_sols_skills",
  needsNames: true,
  read: (data, names) => ownedOf(data.ids, names.skills),
  summary: ({ owned, total }, { t }) =>
    t("widget_nine_sols_skills_summary", { total, all: owned.length }),
  render: ({ owned, total }, view) => {
    const { box, text } = view;
    const isSide = box.w >= SIDE_HEAD_MIN_PX;
    const { gap, maxScale, side, stack } = SKILLS_LAYOUT;
    const headWidth = isSide ? box.w * side.headShare : box.w - HEAD_PADDING_X;
    const { columns, scale } = fitCells(owned.length, SKILL_CELL, gap, {
      w: isSide ? box.w - headWidth - side.paddingX : box.w - stack.paddingX,
      h: box.h - (isSide ? side.paddingY : stack.headHeight),
    });
    return (
      <div className={splitClass(isSide)}>
        <Head
          width={headWidth}
          size={138}
          isRow={!isSide}
          figure={text.number(total)}
          label={text.t("widget_nine_sols_of_skills", { all: owned.length })}
        />
        <div
          className="nine-sols-grid"
          style={{
            gap: `${gap.y}px ${gap.x}px`,
            gridTemplateColumns: `repeat(${columns}, max-content)`,
          }}
        >
          {owned.map((isOwned, index) => (
            <SheetCell
              key={index}
              view={view}
              id="sheet/skills"
              {...SKILL_SHEET}
              index={index}
              width={SKILL_CELL.w * Math.min(scale, maxScale)}
              className={isOwned ? "nine-sols-pop" : "nine-sols-missing-skill"}
              style={delay(index * CELL_STAGGER_SECONDS)}
            />
          ))}
        </div>
      </div>
    );
  },
});

const ARROW_SUFFIXES = ["", " S", " X"];

export const NineSolsArrowsWidget = nineSolsWidget({
  type: "g_nine_sols_arrows",
  needsNames: true,
  read: (data, names) => {
    const ids = readIds(data.ids);
    const arrows = names.arrows.map(([name, levels]) => ({
      name,
      all: levels.length,
      level: levels.findLastIndex((id) => ids.has(id)) + 1,
    }));
    const total = arrows.reduce((sum, { level }) => sum + level, 0);
    const all = arrows.reduce((sum, arrow) => sum + arrow.all, 0);
    return total ? { arrows, total, all } : null;
  },
  summary: ({ total, all }, { t }) =>
    t("widget_nine_sols_arrows_summary", { total, all }),
  render: ({ arrows, total, all }, view) => {
    const { box, text } = view;
    return (
      <div className="nine-sols-arrows">
        <Picture view={view} id="ui/bow" className="nine-sols-arrows__bow" />
        <Head
          width={box.w - HEAD_PADDING_X}
          size={84}
          figure={`${total}/${all}`}
          label={text.t("widget_nine_sols_arrow_levels")}
        />
        {arrows.map(({ name, level, all: levels }, index) => (
          <div
            key={name}
            className={
              level
                ? "nine-sols-arrows__row"
                : "nine-sols-arrows__row nine-sols-arrows__row--missing"
            }
          >
            <span className="nine-sols-arrows__icon">
              <Picture
                view={view}
                id={`arrow/${index + 1}-${Math.max(level, 1)}`}
              />
            </span>
            <span className="nine-sols-arrows__text">
              <Note width={box.w - 116} size={18}>
                {`${name}${ARROW_SUFFIXES[level - 1] ?? ""}`}
              </Note>
              <span className="nine-sols-arrows__levels">
                {Array.from({ length: levels }, (_, step) => (
                  <i
                    key={step}
                    className={step < level ? "is-lit" : undefined}
                  />
                ))}
              </span>
            </span>
          </div>
        ))}
      </div>
    );
  },
});

export const NineSolsHealsWidget = nineSolsWidget({
  type: "g_nine_sols_heals",
  read: (data) => {
    const charges = amount(data.charges);
    return charges ? { charges, pipeLevel: amount(data.pipeLevel) ?? 0 } : null;
  },
  summary: ({ charges, pipeLevel }, { t }) =>
    t("widget_nine_sols_heals_summary", {
      charges,
      all: MAX_HEALS,
      level: pipeLevel,
      max: MAX_PIPE_LEVEL,
    }),
  render: ({ charges, pipeLevel }, view) => {
    const { box, isWide, text } = view;
    const { pipePx, figurePx } = isWide
      ? HEALS_LAYOUT.wide
      : HEALS_LAYOUT.narrow;
    const width = box.w - pipePx - figurePx - HEALS_LAYOUT.paddingX;
    return (
      <div className="nine-sols-heals">
        <Comic width={figurePx} size={128} className="nine-sols-heals__figure">
          {text.number(charges)}
        </Comic>
        <div className="nine-sols-heals__text" style={{ width }}>
          <Label width={width} size={32}>
            {text.t("widget_nine_sols_heals_loaded")}
          </Label>
          <span className="nine-sols-heals__doses">
            {DOSES.map((dose) => (
              <Picture
                key={dose}
                view={view}
                id="ui/dose"
                className={
                  dose < charges ? "nine-sols-dose" : "nine-sols-dose--missing"
                }
                style={{
                  width: Math.min(
                    HEALS_LAYOUT.doseMaxPx,
                    width / MAX_HEALS - HEALS_LAYOUT.doseGap
                  ),
                  height: "auto",
                  ...delay(dose * CELL_STAGGER_SECONDS),
                }}
              />
            ))}
          </span>
          <Note width={width} size={18}>
            {text.t("widget_nine_sols_pipe_vials", {
              total: Math.max(charges - STARTING_HEALS, 0),
              all: MAX_HEALS - STARTING_HEALS,
            })}
          </Note>
          <Note width={width} size={18} className="nine-sols-heals__level">
            {text.t("widget_nine_sols_pipe_level", {
              level: pipeLevel,
              all: MAX_PIPE_LEVEL,
            })}
          </Note>
        </div>
        <Picture
          view={view}
          id="ui/pipe"
          className="nine-sols-heals__pipe"
          style={{ width: pipePx }}
        />
      </div>
    );
  },
});

export const NineSolsQiWidget = nineSolsWidget({
  type: "g_nine_sols_qi",
  read: (data) => amount(data.charges) || null,
  summary: (charges, { t }) =>
    t("widget_nine_sols_qi_summary", { charges, all: MAX_QI }),
  render: (charges, view) => {
    const { box, text } = view;
    return (
      <div className="nine-sols-qi">
        <div className="nine-sols-qi__top">
          <Comic width={box.w * 0.42} size={68}>
            {`${charges}/${MAX_QI}`}
          </Comic>
          <span className="nine-sols-qi__fan">
            {TALISMANS.map((index) => (
              <Picture
                key={index}
                view={view}
                id="ui/talisman"
                className={
                  index < charges ? undefined : "nine-sols-qi__missing"
                }
                style={{
                  rotate: `${(index - (MAX_QI - 1) / 2) * TALISMAN_TILT_DEGREES}deg`,
                }}
              />
            ))}
          </span>
        </div>
        <Label width={box.w - 24} size={28}>
          {text.t("widget_nine_sols_qi_charges")}
        </Label>
      </div>
    );
  },
});
