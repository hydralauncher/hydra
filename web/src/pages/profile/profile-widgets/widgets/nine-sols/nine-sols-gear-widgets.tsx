import { useState } from "react";
import cn from "classnames";
import { fitCells } from "../slot-game/cell-grid";
import { delay, Picture } from "../slot-game/stats-parts";
import { amount, ownedOf, readIds } from "./nine-sols-data";
import { isRow } from "./nine-sols-layout";
import {
  Backdrop,
  Comic,
  Head,
  Label,
  Note,
  SheetCell,
} from "./nine-sols-parts";
import { nineSolsWidget, type NineSolsView } from "./nine-sols-widget";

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
const JADES_SMALL = { jadePx: 92, figure: 56, label: 33 };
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
  tall: { paddingX: 28, jadeMaxPx: 88, pipMaxPx: 22 },
  pipGap: 2,
};
const SKILLS_LAYOUT = {
  gap: { x: 3, y: 3 },
  maxScale: 1,
  figure: 138,
  rowFigure: 88,
  side: {
    headMaxPx: 206,
    rowHeadMaxPx: 270,
    headShare: 0.35,
    paddingX: 32,
    paddingY: 14,
  },
  stack: { paddingX: 20, headHeight: 104 },
};
const HEAD_PADDING_X = 32;

const splitClass = (isSide: boolean) =>
  isSide ? "nine-sols-split" : "nine-sols-split nine-sols-split--stack";

interface JadesValue {
  owned: boolean[];
  total: number;
}

interface JadesProps {
  value: JadesValue;
  view: NineSolsView;
}

/** The costliest jade the player owns. */
const bestJade = ({ owned }: JadesValue, { names }: NineSolsView) =>
  names.jades.reduce(
    (best, [, , cost], index) =>
      owned[index] && (best < 0 || cost > names.jades[best][2]) ? index : best,
    -1
  );

function JadesSmall({ value, view }: Readonly<JadesProps>) {
  const { box, text } = view;
  const width = box.w - JADES_SMALL.jadePx - HEAD_PADDING_X;
  return (
    <>
      <Backdrop view={view} id="ui/pattern" className="nine-sols-pattern" />
      <div className="nine-sols-jades nine-sols-jades--small">
        <span>
          <Comic
            width={width}
            size={JADES_SMALL.figure}
            className="nine-sols-jades__figure"
          >
            {`${value.total}/${value.owned.length}`}
          </Comic>
          <Label width={width} size={JADES_SMALL.label}>
            {text.t("widget_nine_sols_jades")}
          </Label>
        </span>
        <SheetCell
          view={view}
          id="sheet/jades"
          {...JADE_SHEET}
          index={bestJade(value, view)}
          width={JADES_SMALL.jadePx}
          className="nine-sols-pop"
        />
      </div>
    </>
  );
}

/** All the jades. The one under the pointer rises and shows its name. */
function JadesGrid({ value, view }: Readonly<JadesProps>) {
  const { owned, total } = value;
  const { box, names, text } = view;
  const [pointed, setPointed] = useState<number | null>(null);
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
  let pointedName = "\u00a0";
  if (pointed !== null) {
    pointedName = owned[pointed]
      ? names.jades[pointed][1]
      : text.t("widget_nine_sols_jade_missing");
  }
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
          note={pointedName}
        />
        <div
          className="nine-sols-grid"
          onPointerLeave={() => setPointed(null)}
          style={{
            gap: `${gap.y}px ${gap.x}px`,
            gridTemplateColumns: `repeat(${columns}, max-content)`,
          }}
        >
          {owned.map((isOwned, index) => (
            <span
              key={index}
              className="nine-sols-jade"
              onPointerEnter={() => setPointed(index)}
            >
              <SheetCell
                view={view}
                id="sheet/jades"
                {...JADE_SHEET}
                index={index}
                width={width}
                className={isOwned ? "nine-sols-pop" : "nine-sols-missing-jade"}
                style={delay(index * CELL_STAGGER_SECONDS)}
              />
            </span>
          ))}
        </div>
      </div>
    </>
  );
}

export const NineSolsJadesWidget = nineSolsWidget({
  type: "g_nine_sols_jades",
  needsNames: true,
  read: (data, names) => ownedOf(data.ids, names.jades),
  summary: ({ owned, total }, { t }) =>
    t("widget_nine_sols_jades_summary", { total, all: owned.length }),
  render: (value, view) =>
    isRow(view.box) ? (
      <JadesSmall value={value} view={view} />
    ) : (
      <JadesGrid value={value} view={view} />
    ),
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
    const { gap, cellPadding, pipGap, tall } = LOADOUT_LAYOUT;
    const isTall = !isRow(box);
    const sideHeadWidth = isWide
      ? Math.min(LOADOUT_LAYOUT.headMaxPx, box.w * LOADOUT_LAYOUT.headShare)
      : LOADOUT_LAYOUT.narrowHeadPx;
    const headWidth = isTall ? box.w - tall.paddingX : sideHeadWidth;
    const area = isTall
      ? headWidth
      : box.w - headWidth - LOADOUT_LAYOUT.paddingX;
    const width = Math.min(
      LOADOUT_CELL_MAX_PX,
      (area - gap * (jades.length - 1)) / jades.length
    );
    const hasNames = width >= JADE_NAME_MIN_PX;
    const pipWidth = Math.min(
      isTall ? tall.pipMaxPx : LOADOUT_LAYOUT.pipMaxPx,
      (width - cellPadding) / MAX_JADE_COST - pipGap
    );
    const rowJadeMax = hasNames
      ? LOADOUT_LAYOUT.namedJadeMaxPx
      : LOADOUT_LAYOUT.unnamedJadeMaxPx;
    const jadeWidth = Math.min(
      isTall ? tall.jadeMaxPx : rowJadeMax,
      width - cellPadding
    );
    return (
      <div className={cn(splitClass(!isTall), "nine-sols-loadout")}>
        <Head
          width={headWidth}
          size={78}
          isRow={isTall}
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
                <Note width={width - cellPadding} size={16} wraps={isTall}>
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
    const isSide = box.w >= SIDE_HEAD_MIN_PX || isRow(box);
    const { gap, maxScale, side, stack } = SKILLS_LAYOUT;
    const headWidth = isSide
      ? Math.min(
          isRow(box) ? side.rowHeadMaxPx : side.headMaxPx,
          box.w * side.headShare
        )
      : box.w - HEAD_PADDING_X;
    const { columns, scale } = fitCells(owned.length, SKILL_CELL, gap, {
      w: isSide ? box.w - headWidth - side.paddingX : box.w - stack.paddingX,
      h: box.h - (isSide ? side.paddingY : stack.headHeight),
    });
    return (
      <div className={splitClass(isSide)}>
        <Head
          width={headWidth}
          size={isRow(box) ? SKILLS_LAYOUT.rowFigure : SKILLS_LAYOUT.figure}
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

const ARROWS_LAYOUT = {
  poster: { bow: true, isHeadRow: false },
  side: { bow: true, isHeadRow: false, headShare: 0.44, listShare: 0.47 },
  compact: { bow: false, isHeadRow: true },
  row: { bow: true, isHeadRow: false, headShare: 0.2, bowShare: 0.2 },
  narrowRow: { bow: false, isHeadRow: false, headShare: 0.27, bowShare: 0 },
};
const ARROWS_POSTER_MIN_PX = 500;
const ARROWS_WIDE_MIN_PX = 500;
const ARROW_TILE_NAME_MIN_PX = 130;
const ARROW_ICON_SPACE_PX = 92;
const ARROW_TILE_GAP_PX = 8;
const ARROW_LIST_PADDING_X = 24;
const ARROW_FIGURE_SIZE = 84;
const ARROW_NAME_SIZE = { tile: 16, row: 18 };

const arrowsMode = ({ w, h }: NineSolsView["box"]) => {
  const isWideCard = w >= ARROWS_WIDE_MIN_PX;
  if (h < ARROWS_POSTER_MIN_PX) {
    if (isRow({ w, h })) return isWideCard ? "row" : "narrowRow";
    return isWideCard ? "side" : "compact";
  }
  return "poster";
};

/** The widths of the head and of the text in one arrow row. */
const arrowWidths = (
  mode: keyof typeof ARROWS_LAYOUT,
  { w }: NineSolsView["box"],
  count: number
) => {
  if (mode === "side") {
    const { headShare, listShare } = ARROWS_LAYOUT.side;
    return { head: w * headShare, text: w * listShare - ARROW_ICON_SPACE_PX };
  }
  if (mode === "row" || mode === "narrowRow") {
    const { headShare, bowShare } = ARROWS_LAYOUT[mode];
    const head = w * headShare;
    const area = w - head - w * bowShare - HEAD_PADDING_X;
    return { head, text: area / count - ARROW_TILE_GAP_PX };
  }
  return {
    head: w - HEAD_PADDING_X,
    text: w - ARROW_LIST_PADDING_X - ARROW_ICON_SPACE_PX,
  };
};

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
    const mode = arrowsMode(box);
    const layout = ARROWS_LAYOUT[mode];
    const widths = arrowWidths(mode, box, arrows.length);
    const isTile = mode === "row" || mode === "narrowRow";
    const hasNames = !isTile || widths.text >= ARROW_TILE_NAME_MIN_PX;
    return (
      <div className={`nine-sols-arrows nine-sols-arrows--${mode}`}>
        <div className="nine-sols-arrows__lead">
          {layout.bow && (
            <Picture
              view={view}
              id="ui/bow"
              className="nine-sols-arrows__bow"
            />
          )}
          <Head
            width={widths.head}
            size={ARROW_FIGURE_SIZE}
            isRow={layout.isHeadRow}
            figure={`${total}/${all}`}
            label={text.t("widget_nine_sols_arrow_levels")}
          />
        </div>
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
              {hasNames && (
                <Note
                  width={widths.text}
                  size={isTile ? ARROW_NAME_SIZE.tile : ARROW_NAME_SIZE.row}
                >
                  {`${name}${ARROW_SUFFIXES[level - 1] ?? ""}`}
                </Note>
              )}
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
