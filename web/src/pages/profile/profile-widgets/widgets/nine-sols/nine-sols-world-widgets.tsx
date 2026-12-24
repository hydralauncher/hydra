import { useState } from "react";
import cn from "classnames";
import { Picture } from "../slot-game/stats-parts";
import { ownedOf, readIds } from "./nine-sols-data";
import { isNarrow, isRow } from "./nine-sols-layout";
import { Head, Note } from "./nine-sols-parts";
import { nineSolsWidget, type NineSolsView } from "./nine-sols-widget";

const NODES_SIDE_MIN_PX = 500;
const NODES_LIST_MIN_PX = 500;
const NODE_STEP_PX = 20;
const NODES_WIDE_MIN_PX = 900;
const NODES_LAYOUT = {
  posterFigure: 130,
  sideHeadPx: 224,
  wideHeadPx: 380,
  columnGap: 40,
  sidePaddingX: 36,
  stackPaddingX: 32,
  marksGap: 8,
};
const RECORDS_STRIP_MIN_PX = 700;
const RECORDS_GALLERY_MIN_PX = 760;
const RECORD_THUMB_GAP_PX = 6;
const RECORDS_LAYOUT = {
  strip: {
    figureSize: 70,
    headPx: 236,
    showPx: 270,
    thumbPx: 72,
    thumbRows: 1,
    nameSize: 17,
  },
  gallery: {
    figureSize: 80,
    headPx: 270,
    showPx: 376,
    thumbPx: 84,
    thumbRows: 4,
    nameSize: 20,
  },
  stack: {
    figureSize: 70,
    headPx: 0,
    showPx: 0,
    thumbPx: 60,
    thumbRows: 1,
    nameSize: 18,
  },
  pair: {
    figureSize: 70,
    headPx: 0,
    showPx: 0,
    thumbPx: 0,
    thumbRows: 0,
    nameSize: 17,
  },
  paddingX: 26,
  pairHeadShare: 0.45,
};

export const NineSolsNodesWidget = nineSolsWidget({
  type: "g_nine_sols_nodes",
  needsNames: true,
  read: (data, names) => {
    const ids = readIds(data.ids);
    const areas = names.nodes.map(([name, nodes]) => ({
      name,
      all: nodes.length,
      found: nodes.filter((id) => ids.has(id)).length,
    }));
    const total = areas.reduce((sum, { found }) => sum + found, 0);
    const all = areas.reduce((sum, area) => sum + area.all, 0);
    return total ? { areas, total, all } : null;
  },
  summary: ({ areas, total, all }, { t }) =>
    [
      t("widget_nine_sols_nodes_summary", { total, all }),
      ...areas.map((area) => `${area.name}: ${area.found}/${area.all}.`),
    ].join(" "),
  render: ({ areas, total, all }, view) => {
    const { box, text } = view;
    const isSide = box.w >= NODES_SIDE_MIN_PX;
    const { sideHeadPx, wideHeadPx, sidePaddingX, stackPaddingX } =
      NODES_LAYOUT;
    const isWideCard = box.w >= NODES_WIDE_MIN_PX;
    const stackWidth = box.w - stackPaddingX;
    const sideWidth = isWideCard ? wideHeadPx : sideHeadPx;
    const headWidth = isSide ? sideWidth : stackWidth;
    const listWidth = isSide ? box.w - headWidth - sidePaddingX : stackWidth;
    const mostNodes = Math.max(...areas.map((area) => area.all));
    const columnWidth = isWideCard
      ? (listWidth - NODES_LAYOUT.columnGap) / 2
      : listWidth;
    const nameWidth =
      columnWidth - mostNodes * NODE_STEP_PX - NODES_LAYOUT.marksGap;
    if (isNarrow(box) || (!isSide && box.h < NODES_LIST_MIN_PX)) {
      return (
        <>
          <Picture view={view} id="ui/roots" className="nine-sols-nodes__map" />
          <Head
            width={stackWidth}
            size={NODES_LAYOUT.posterFigure}
            figure={text.number(total)}
            label={text.t("widget_nine_sols_root_nodes")}
            note={text.t("widget_nine_sols_of", { all })}
            className="nine-sols-nodes__poster"
          />
        </>
      );
    }
    return (
      <>
        <Picture view={view} id="ui/roots" className="nine-sols-nodes__map" />
        <div
          className={
            isSide
              ? "nine-sols-split"
              : "nine-sols-split nine-sols-split--stack"
          }
        >
          <Head
            width={headWidth}
            size={160}
            isRow={!isSide}
            figure={text.number(total)}
            label={text.t("widget_nine_sols_root_nodes")}
            note={text.t("widget_nine_sols_of", { all })}
          />
          <div
            className={cn("nine-sols-nodes__list", {
              "nine-sols-nodes__list--wide": isWideCard,
            })}
            style={{ width: listWidth }}
          >
            {areas.map((area) => (
              <span key={area.name} className="nine-sols-nodes__area">
                <Note width={nameWidth} size={18}>
                  {area.name}
                </Note>
                <span
                  className="nine-sols-nodes__marks"
                  style={{ width: mostNodes * NODE_STEP_PX }}
                >
                  {Array.from({ length: area.all }, (_, index) => (
                    <i
                      key={index}
                      className={index < area.found ? "is-lit" : undefined}
                    />
                  ))}
                </span>
              </span>
            ))}
          </div>
        </div>
      </>
    );
  },
});

const recordsMode = (box: NineSolsView["box"]) => {
  if (isRow(box)) return box.w >= RECORDS_STRIP_MIN_PX ? "strip" : "pair";
  return box.w >= RECORDS_GALLERY_MIN_PX ? "gallery" : "stack";
};

/** How many thumbs the card has room for beside the open record. */
const thumbsOf = (
  mode: ReturnType<typeof recordsMode>,
  { w }: NineSolsView["box"]
) => {
  const { headPx, showPx, thumbPx, thumbRows } = RECORDS_LAYOUT[mode];
  if (!thumbPx) return Infinity;
  const area = w - headPx - showPx - RECORDS_LAYOUT.paddingX;
  const columns = Math.floor(
    (area + RECORD_THUMB_GAP_PX) / (thumbPx + RECORD_THUMB_GAP_PX)
  );
  return Math.max(columns, 1) * thumbRows;
};

/** One found record in large, with others to pick from. */
function Records({
  owned,
  total,
  view,
}: Readonly<{ owned: boolean[]; total: number; view: NineSolsView }>) {
  const { art, box, names, text } = view;
  const [picked, setPicked] = useState(0);
  const mode = recordsMode(box);
  const { headPx, showPx, thumbPx, figureSize, nameSize } =
    RECORDS_LAYOUT[mode];
  const isPair = mode === "pair";
  const pairHeadPx = isPair
    ? box.w * RECORDS_LAYOUT.pairHeadShare
    : box.w - RECORDS_LAYOUT.paddingX;
  const found = names.records
    .filter(([id], index) => owned[index] && art.item(`record/${id}`))
    .slice(-thumbsOf(mode, box));
  const open = found[picked % Math.max(found.length, 1)];
  const showWidth = showPx || (isPair ? box.w - pairHeadPx : box.w);
  const shown = open && (
    <>
      <span key={open[0]} className="nine-sols-records__art">
        <Picture view={view} id={`record/${open[0]}`} />
      </span>
      <Note width={showWidth - RECORDS_LAYOUT.paddingX} size={nameSize}>
        {open[1]}
      </Note>
    </>
  );
  return (
    <div className={`nine-sols-records nine-sols-records--${mode}`}>
      <Head
        width={headPx || pairHeadPx}
        size={figureSize}
        isRow={mode === "stack"}
        figure={`${total}/${owned.length}`}
        label={text.t("widget_nine_sols_records_found")}
      />
      {isPair && found.length > 1 ? (
        <button
          type="button"
          className="nine-sols-button nine-sols-records__show"
          aria-label={text.t("widget_nine_sols_next_record")}
          onClick={() => setPicked((picked + 1) % found.length)}
        >
          {shown}
        </button>
      ) : (
        <div
          className="nine-sols-records__show"
          style={showPx ? { width: showPx } : undefined}
        >
          {shown}
        </div>
      )}
      {!isPair && (
        <div
          className="nine-sols-records__thumbs"
          style={{ gap: RECORD_THUMB_GAP_PX }}
        >
          {found.map((record, index) => (
            <button
              key={record[0]}
              type="button"
              className="nine-sols-button nine-sols-records__thumb"
              style={{ width: thumbPx }}
              aria-label={record[1]}
              aria-pressed={record === open}
              onClick={() => setPicked(index)}
            >
              <Picture view={view} id={`record/${record[0]}`} />
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

export const NineSolsDatabaseWidget = nineSolsWidget({
  type: "g_nine_sols_database",
  needsNames: true,
  hasControls: true,
  read: (data, names) => ownedOf(data.ids, names.records),
  summary: ({ owned, total }, { t }) =>
    t("widget_nine_sols_database_summary", { total, all: owned.length }),
  render: ({ owned, total }, view) => (
    <Records owned={owned} total={total} view={view} />
  ),
});
