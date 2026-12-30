import { useId, useRef, useState, type KeyboardEvent } from "react";
import cn from "classnames";
import { mapRecords, readFlag, readNum } from "../slot-game/raw-read";
import {
  AwardDetails,
  Highlight,
  InkLine,
  Part,
  Ribbon,
  ribbonAt,
  TotalStar,
  type Award,
} from "./persona-5-royal-awards-parts";
import { GameCard, useGame } from "./persona-5-royal-game";
import { cardWidth } from "./persona-5-royal-layout";
import { Banner, useArtUrl, vars } from "./persona-5-royal-parts";
import { Tip, TipHost, TipLines } from "./persona-5-royal-tips";
import { Track } from "./persona-5-royal-track";
import { persona5RoyalWidget } from "./persona-5-royal-widget";

const STAGE_W = 1416;
const SCALE = { desk: 0.5, phone: 0.42 };
const NATIVE_H = 348;
const EXTRA_SHIFT = 0.45;
const ROWS = { desk: 9, phone: 4 };
const ROW_PX = 38.75;
const LIST_TOP_PX = 194;
const ROW_LEFT = { start: 125, step: 7.9, text: 187, end: 588 };
const ROW_PADDING_PX = 62;
const HIGHLIGHT = { left: 72, top: 174, textTop: 24 };
const HIGHLIGHT_COLOR = "#12e4ff";
const SCROLL_ROWS = 3;
const THUMB_REACH_PX = 98;
const DONE_BONUS = 10;
const EMPTY_GROUP = 3;
const NUDGE_MS = 100;
const NUDGE_PX = 21;
const WALL_DRIFT = { step: 37, loop: 260 };
const GROUPS = ["school", "confidants", "battle", "phantom"] as const;

const TAB_AREAS = [
  "62,118 272,40 283,85 138,133 140,144 72,158",
  "138,133 283,85 281,78 367,49 376,86 375,95 292,122 297,142 145,170",
  "292,122 375,95 374,92 476,56 475,107 440,119.5 436,124 412,131 415,147 300,161",
  "412,131 436,124 440,119.5 475,107 475,90 690,43 690,117 416,172",
];

const rowLeft = (row: number) =>
  ROW_LEFT.text + Math.round(ROW_LEFT.step * row);

const tabClip = (points: string) =>
  `polygon(${points
    .split(" ")
    .map((point) =>
      point
        .split(",")
        .map((value) => `${value}px`)
        .join(" ")
    )
    .join(", ")})`;

interface Selection {
  group: number;
  index: number;
}

function firstSelection(groups: readonly (readonly Award[])[]): Selection {
  let best = { group: EMPTY_GROUP, index: 0, score: -1 };
  groups.forEach((awards, group) =>
    awards.forEach(({ progress, goal, medals, isDone }, index) => {
      const score = isDone ? DONE_BONUS + medals : progress / goal;
      if (score > best.score) best = { group, index, score };
    })
  );
  return best;
}

function keepInView(first: number, index: number, count: number, rows: number) {
  let next = first;
  if (index < next + 1) next = index - 1;
  if (index > next + rows - 2) next = index - rows + 2;
  return Math.max(0, Math.min(count - rows, next));
}

function AwardsCard({
  groups,
  isEmpty,
}: Readonly<{ groups: readonly (readonly Award[])[]; isEmpty: boolean }>) {
  const { box, names, table, say } = useGame();
  const wall = useArtUrl("height");
  const listId = useId();
  const isPhone = cardWidth(box.w) === "narrow";
  const kind = isPhone ? "phone" : "desk";
  const rows = ROWS[kind];
  const scale = (SCALE[kind] * box.h) / NATIVE_H;
  const width = box.w / scale;
  const extra = width - STAGE_W;
  const shift = extra > 0 || isPhone ? Math.max(0, extra) * EXTRA_SHIFT : extra;

  const [picked, setPicked] = useState(() =>
    isEmpty ? { group: EMPTY_GROUP, index: 0 } : firstSelection(groups)
  );
  const [indexes, setIndexes] = useState<Record<number, number>>({});
  const [first, setFirst] = useState(() =>
    keepInView(0, picked.index, groups[picked.group].length, rows)
  );
  const [isFocused, setIsFocused] = useState(false);
  const [turns, setTurns] = useState(0);
  const [hoveredTab, setHoveredTab] = useState<number | null>(null);
  const backRef = useRef<SVGGElement>(null);
  const nextRef = useRef<SVGGElement>(null);
  const tabRefs = useRef<(HTMLButtonElement | null)[]>([]);

  const awards = groups[picked.group];
  const award = awards[picked.index];
  const lastFirst = Math.max(0, awards.length - rows);
  const top = Math.min(first, lastFirst);
  const shown = awards.slice(top, top + rows);
  const all = groups.flat();
  const done = all.filter(({ isDone }) => isDone).length;
  const [x, y] = ribbonAt(picked.index);

  const pick = (index: number, keepsScroll = true) => {
    const next = Math.max(0, Math.min(awards.length - 1, index));
    setPicked({ group: picked.group, index: next });
    setIsFocused(true);
    if (!keepsScroll) setFirst(keepInView(top, next, awards.length, rows));
  };
  const openGroup = (group: number) => {
    if (group === picked.group) return;
    const index = indexes[group] ?? 0;
    setIndexes({ ...indexes, [picked.group]: picked.index });
    setPicked({ group, index });
    setFirst(keepInView(0, index, groups[group].length, rows));
    setIsFocused(false);
    setTurns(turns + 1);
  };
  const turnGroup = (by: number) => {
    const group = (picked.group + by + groups.length) % groups.length;
    openGroup(group);
    (by > 0 ? nextRef : backRef).current?.animate(
      [
        { translate: "0 0" },
        { translate: `${NUDGE_PX * by}px ${-4 * by}px`, offset: 0.34 },
        { translate: `${6 * by}px ${-by}px`, offset: 0.67 },
        { translate: "0 0" },
      ],
      { duration: NUDGE_MS }
    );
    return group;
  };
  const scrollTo = (row: number) => {
    setFirst(Math.max(0, Math.min(lastFirst, row)));
    setIsFocused(false);
  };

  const onKeyDown = (event: KeyboardEvent) => {
    const isInList =
      event.target instanceof Element && event.target.role === "listbox";
    const moves: Record<string, number> = {
      ArrowDown: picked.index + (isFocused ? 1 : 0),
      ArrowUp: picked.index - (isFocused ? 1 : 0),
      Home: 0,
      End: awards.length - 1,
    };
    if (isInList && event.key in moves) {
      event.preventDefault();
      pick(moves[event.key], false);
      return;
    }
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
    event.preventDefault();
    const group = turnGroup(event.key === "ArrowRight" ? 1 : -1);
    if (!isInList) tabRefs.current[group]?.focus();
  };

  const row = picked.index - top;
  const isRowLit = isFocused && row >= 0 && row < shown.length;
  const { tabs } = names.shapes;
  const plate = tabClip(tabs[picked.group][2]);
  const wallStyle = { backgroundImage: wall };

  return (
    <div
      className={cn("p5r-awards", {
        "p5r-awards--empty": isEmpty,
        "p5r-awards--narrow": isPhone,
      })}
    >
      <div
        className="p5r-awards__stage"
        inert={isEmpty}
        style={{
          width,
          transform: `scale(${scale})`,
          ...vars({ "--shift": `${shift}px` }),
        }}
      >
        <div
          className="p5r-awards__camera"
          style={vars({
            "--x": `${x}px`,
            "--y": `${y}px`,
            "--ty": award.isDone ? "246px" : "262px",
            "--bx": `${-(picked.index * WALL_DRIFT.step) % WALL_DRIFT.loop}px`,
          })}
        >
          <i className="p5r-awards__wall" style={wallStyle} />
          <i className="p5r-awards__light is-first" />
          <i className="p5r-awards__light is-second" />
          <div
            key={picked.group}
            className={cn("p5r-awards__ribbon", { "is-entering": turns > 0 })}
          >
            <Ribbon awards={awards} />
          </div>
        </div>
        <svg
          className="p5r-awards__sheet"
          viewBox="0 0 800 730"
          aria-hidden="true"
        >
          <g className="p5r-awards__folds">
            <path
              fill="#d81200"
              d="M640 482 706 450 690 520 668 652 630 590Z"
            />
            <path fill="#e21400" d="M445 586 634 584 670 650 445 644Z" />
            <path fill="#b30d00" d="M445 643 670 649 770 730 548 730Z" />
          </g>
          <path fill="#ff1d00" d="M18 -4 582 -4 634 586 213 595Z" />
        </svg>
        <div
          className="p5r-awards__list"
          role="listbox"
          tabIndex={0}
          onKeyDown={onKeyDown}
          aria-label={say(`awards_${GROUPS[picked.group]}`)}
          aria-activedescendant={
            row >= 0 && row < shown.length
              ? `${listId}-${picked.index}`
              : undefined
          }
          onPointerLeave={() => setIsFocused(false)}
          onBlur={() => setIsFocused(false)}
        >
          {shown.map(({ id, isDone }, place) => {
            const index = top + place;
            const left = rowLeft(place);
            const label = table.awards[id] ?? "";
            return (
              <div
                key={id}
                id={`${listId}-${index}`}
                role="option"
                aria-selected={index === picked.index}
                aria-label={
                  isDone ? `${label}, ${say("awards_completed")}` : label
                }
                className={cn("p5r-awards__row", {
                  "is-on": isRowLit && place === row,
                })}
                style={{
                  left: left - ROW_PADDING_PX,
                  top: LIST_TOP_PX + ROW_PX * place,
                }}
                onPointerEnter={() => pick(index)}
                onPointerDown={() => pick(index)}
              >
                {isDone && (
                  <>
                    <Part id="w:s0" x={14} y={-8} />
                    <Part id="w:s1" x={14} y={-8} />
                  </>
                )}
                <InkLine
                  text={label}
                  color="#ffffff"
                  maxWidth={ROW_LEFT.end - left}
                  className="p5r-awards__name"
                />
              </div>
            );
          })}
          {isRowLit && (
            <Highlight
              text={table.awards[awards[picked.index].id] ?? ""}
              maxWidth={ROW_LEFT.end - rowLeft(row)}
              className="p5r-awards__highlight"
              style={{
                left: rowLeft(row) - HIGHLIGHT.left,
                top: HIGHLIGHT.top + ROW_PX * row,
              }}
            >
              {shown.map(({ id }, place) =>
                Math.abs(place - row) > 1 ? null : (
                  <InkLine
                    key={id}
                    text={table.awards[id] ?? ""}
                    color={HIGHLIGHT_COLOR}
                    maxWidth={ROW_LEFT.end - rowLeft(place)}
                    className="p5r-awards__part"
                    style={{
                      left:
                        rowLeft(place) - 2 - (rowLeft(row) - HIGHLIGHT.left),
                      top: HIGHLIGHT.textTop + ROW_PX * (place - row),
                    }}
                  />
                )
              )}
            </Highlight>
          )}
        </div>
        <div className="p5r-awards__scrollbar">
          <Part id="w:sb" x={600} y={415} />
          <i
            className="p5r-awards__thumb"
            style={{
              transform: `translateY(${lastFirst ? (THUMB_REACH_PX * top) / lastFirst : 0}px)`,
            }}
          />
          {!isEmpty && (
            <>
              <Track
                className="p5r-awards__track"
                onMove={(share) => scrollTo(Math.round(share * lastFirst))}
              />
              {[-1, 1].map((by) => (
                <button
                  key={by}
                  type="button"
                  tabIndex={-1}
                  className={cn("p5r-awards__scroll", {
                    "is-up": by < 0,
                    "is-down": by > 0,
                  })}
                  aria-label={say(by < 0 ? "awards_up" : "awards_down")}
                  onClick={() => scrollTo(top + by * SCROLL_ROWS)}
                />
              ))}
            </>
          )}
        </div>
        <div
          className="p5r-awards__tabs"
          role="tablist"
          style={vars({ "--plate": plate })}
        >
          <TabShapes backRef={backRef} nextRef={nextRef} />
          {!isEmpty &&
            [-1, 1].map((by) => (
              <button
                key={by}
                type="button"
                tabIndex={-1}
                className={cn("p5r-awards__category", {
                  "is-back": by < 0,
                })}
                aria-label={say(by < 0 ? "previous_group" : "next_group")}
                onKeyDown={onKeyDown}
                onClick={() => turnGroup(by)}
              />
            ))}
          <div className="p5r-awards__tab-fill">
            <i className="p5r-awards__tab-plate" />
            {hoveredTab !== null && hoveredTab !== picked.group && (
              <i
                className="p5r-awards__tab-hover"
                style={{ clipPath: tabClip(tabs[hoveredTab][2]) }}
              />
            )}
          </div>
          {tabs.map(([left, tabTop, points], group) => {
            const isOn = group === picked.group;
            const art = (tint?: string) => (
              <Part
                id={`w:t${group}`}
                x={left}
                y={tabTop}
                tint={tint}
                text={say(`awards_${GROUPS[group]}`)}
              />
            );
            const content = (
              <>
                <i
                  className="p5r-awards__tab-area"
                  style={{ clipPath: tabClip(TAB_AREAS[group]) }}
                />
                {art()}
                {isOn && (
                  <span className="p5r-awards__tab-name">{art("#0a0a0a")}</span>
                )}
                {!isOn && hoveredTab === group && (
                  <span
                    className="p5r-awards__tab-hint"
                    style={{ clipPath: tabClip(points) }}
                  >
                    {art("#0a0a0a")}
                  </span>
                )}
              </>
            );
            const className = cn("p5r-awards__tab", { "is-on": isOn });
            return (
              <button
                key={points}
                ref={(element) => {
                  tabRefs.current[group] = element;
                }}
                type="button"
                role="tab"
                aria-selected={isOn}
                aria-label={say(`awards_${GROUPS[group]}`)}
                className={className}
                onPointerEnter={() => setHoveredTab(group)}
                onPointerLeave={() => setHoveredTab(null)}
                onFocus={() => setHoveredTab(group)}
                onBlur={() => setHoveredTab(null)}
                onKeyDown={onKeyDown}
                onClick={() => openGroup(group)}
              >
                {content}
              </button>
            );
          })}
        </div>
        <TipHost className="p5r-awards__star">
          <TotalStar share={done / Math.max(1, all.length)} />
          <Tip tone="dark" kind="awards">
            <span className="p5r-tip__figure">
              {done}
              <small>{` / ${all.length}`}</small>
            </span>
            <TipLines
              lines={groups.map((items, group) => [
                say(`awards_${GROUPS[group]}`),
                `${items.filter(({ isDone }) => isDone).length}/${items.length}`,
              ])}
            />
          </Tip>
        </TipHost>
        {!isEmpty && (
          <div className="p5r-awards__details">
            <AwardDetails award={award} />
          </div>
        )}
      </div>
      {isEmpty && <Banner>{say("no_awards")}</Banner>}
    </div>
  );
}

function TabShapes({
  backRef,
  nextRef,
}: Readonly<{
  backRef: React.Ref<SVGGElement>;
  nextRef: React.Ref<SVGGElement>;
}>) {
  return (
    <svg
      className="p5r-awards__part"
      width="760"
      height="190"
      viewBox="0 0 760 190"
      aria-hidden="true"
    >
      <path
        fill="#fff"
        d="M53 111 279 31 284 68 292 130 64 169ZM130 110 377 34 370 85 374 130 137 180ZM290 110 482 44 476 97 476 142 292 171ZM408 100 714 28 720 118 408 180Z"
      />
      <g ref={backRef}>
        <path fill="#fff" d="M26 128 75 112 78 158 26 177Z" />
        <path fill="#050505" d="M31 132 62 122 66 158 34 168Z" />
        <path fill="#fff" d="M37 140 70 129 74 147 42 156Z" />
        <path fill="#050505" d="M46 144 60 135 62 150Z" />
      </g>
      <path
        fill="#050505"
        d="M62 118 272 40 281 76 288 128 72 158ZM138 118 367 49 376 86 376 128 145 170ZM300 118 476 56 474 98 474 138 300 161ZM416 108 698 41 700 64 698 115 416 172Z"
      />
      <g ref={nextRef}>
        <path fill="#fff" d="M700 57 749 45 746 101 706 109Z" />
        <path fill="#050505" d="M690 65 739 53 738 95 692 105Z" />
        <path fill="#fff" d="M695 74 730 66 733 86 698 94Z" />
        <path fill="#050505" d="M722 78 707 74 709 88Z" />
      </g>
    </svg>
  );
}

interface AwardsData {
  groups: Award[][];
  done: number;
  total: number;
  isEmpty: boolean;
}

export const Persona5RoyalAwardsWidget = persona5RoyalWidget({
  type: "g_persona_5_royal_awards",
  needsNames: true,
  hasControls: true,
  read: (data, { awards }): AwardsData => {
    const known = new Map(
      mapRecords(data.awards, (item) => ({
        id: readNum(item, "id", -1),
        progress: Math.max(0, readNum(item, "progress")),
        isDone: readFlag(item, "completed"),
      })).map((item) => [item.id, item])
    );
    const groups = awards.groups.map((ids) =>
      ids.map((id): Award => ({
        id,
        progress: known.get(id)?.progress ?? 0,
        goal: Math.max(1, awards.goals[id] ?? 1),
        medals: awards.medals[id] ?? 0,
        isDone: known.get(id)?.isDone ?? false,
      }))
    );
    const all = groups.flat();
    return {
      groups,
      done: all.filter(({ isDone }) => isDone).length,
      total: all.length,
      isEmpty: known.size === 0,
    };
  },
  summary: ({ done, total, isEmpty }, { t }) =>
    isEmpty
      ? t("widget_persona_5_royal_no_awards")
      : t("widget_persona_5_royal_awards_summary", { count: done, total }),
  render: ({ groups, isEmpty }, view) => (
    <GameCard view={view} className="p5r--awards">
      <AwardsCard groups={groups} isEmpty={isEmpty} />
    </GameCard>
  ),
});
