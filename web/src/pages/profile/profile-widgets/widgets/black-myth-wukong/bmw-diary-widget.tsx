import { useLayoutEffect, useRef, useState } from "react";
import cn from "classnames";
import { createBmwWidget, Pane, type CardProps } from "./bmw-widget";
import {
  ArrowKeys,
  Background,
  EmptyCard,
  Fit,
  Head,
  Pic,
  ScrollBox,
  ShrinkToFitName,
  Txt,
  usePicks,
} from "./bmw-parts";
import {
  chapterId,
  FIRST_CHAPTER,
  LAST_CHAPTER,
  languagePairFile,
  list,
  num,
  paragraphsOf,
  record,
  useBmw,
} from "./bmw-view";
import { createGameText } from "../slot-game/game-text";
import { isRecord } from "../slot-game/slot-section";
import { JournalPage } from "./bmw-page";
import type { BmwJournal, JournalCard } from "./bmw-types";

const ROW_PADDING = 40;

interface DiaryDesign {
  x?: number;
  y?: number;
  lw?: number;
  fz?: number;
  low?: number;
  bars?: number;
  d?: [number, number, number, number, number];
}

interface Entry {
  id: number;
  category?: string;
  storyStage?: number;
  portraitCompleted?: boolean;
}

const CATEGORIES = [
  ["lesser_yaoguai", "lesser", "lesserYaoguai"],
  ["yaoguai_chief", "chiefs", "yaoguaiChiefs"],
  ["yaoguai_king", "kings", "yaoguaiKings"],
  ["character", "chars", "characters"],
] as const;

const LAST_ORDER = 999;

const TALL_PAGE_HEIGHT = 160;

const storyOf = (card: JournalCard, entry: Entry) =>
  entry.portraitCompleted === false && !entry.storyStage
    ? []
    : card.s.slice(0, Math.max(1, num(entry.storyStage)));

function DiaryBody({
  data,
  v,
  journal,
}: Readonly<CardProps<DiaryDesign> & { journal: BmwJournal }>) {
  const view = useBmw();
  const save = record(data.journal);
  const entries = list<Entry>(save.list).filter((e) => journal.cards[e.id]);
  const by = new Map(entries.map((entry) => [entry.id, entry]));
  const at = chapterId(data.chapter);
  const unlocked = list<number>(save.unlockOrder).filter((id) => by.has(id));
  const newest = (ids: number[]) => unlocked.findLast((id) => ids.includes(id));
  const groups = CATEGORIES.map(([category, key, field]) => {
    const all = Object.keys(journal.cards)
      .map(Number)
      .filter((id) => journal.cards[id].c === category)
      .sort(
        (a, b) =>
          (journal.cards[a].r ?? LAST_ORDER) -
          (journal.cards[b].r ?? LAST_ORDER)
      );
    return {
      key,
      field,
      name: view.w(key),
      ids: all.filter(
        (id) =>
          by.has(id) ||
          Math.min(LAST_CHAPTER, journal.ch[id] || FIRST_CHAPTER) <= at
      ),
      got: all.filter((id) => by.has(id)),
      total: all.length,
    };
  });
  const seen = useRef(new Set<number>()).current;
  const latest = unlocked.at(-1);
  const firstGroup = Math.max(
    0,
    groups.findIndex((group) =>
      latest === undefined ? group.got.length > 0 : group.got.includes(latest)
    )
  );
  const [turned, setTurned] = useState(false);
  const rows = usePicks<number>(latest ?? groups[firstGroup].got[0], (id) =>
    by.has(id)
  );
  const open = Math.max(
    0,
    groups.findIndex((group) => group.got.includes(rows.selected))
  );
  const listRef = useRef<HTMLDivElement>(null);

  useLayoutEffect(() => {
    const box = listRef.current?.querySelector<HTMLElement>(".bmw-open");
    const row = box?.querySelector<HTMLElement>("[aria-pressed=true]");
    if (box && row) {
      box.scrollTop = row.offsetTop - (box.clientHeight - row.offsetHeight) / 2;
    }
  }, [open]);

  if (v.bars) {
    return (
      <>
        <Background n="bg_notes" />
        <Pane>
          {groups.map((group, index) => {
            const progress = record(save[group.field]);
            const got = num(progress.count);
            const total = num(progress.total) || group.total;
            const shown = newest(group.got) ?? group.got.at(-1) ?? null;
            const cw = v.w / 2;
            const ch = v.h / 2;
            const pageHeight = v.tall ? Math.min(ch, TALL_PAGE_HEIGHT) : ch;
            return (
              <div
                key={group.key}
                className="bmw-cell"
                style={{
                  left: (index % 2) * cw,
                  top: (index >> 1) * ch,
                  width: cw,
                  height: ch,
                }}
              >
                <JournalPage
                  id={shown}
                  journal={journal}
                  x={v.tall ? cw - 106 : 121}
                  y={ch - pageHeight}
                  h={pageHeight}
                  seen={seen}
                  animate={false}
                />
                <Txt x={18} y={44} w={112} z={17} className="bmw-pl">
                  <span>{group.name}</span>
                </Txt>
                <Txt x={18} y={90} w={112} z={28} className="bmw-big">
                  {got}
                  <small> / {total}</small>
                </Txt>
                <div
                  className="bmw-track"
                  style={{ left: 18, top: 128, width: 104 }}
                >
                  <i style={{ width: `${total ? (got / total) * 100 : 0}%` }} />
                </div>
              </div>
            );
          })}
        </Pane>
      </>
    );
  }

  const { x = 12, y = 50, lw = 250, fz = 15 } = v;
  const [dx, dw, px, py, fh] = v.d!;
  const selected = rows.selected;
  const card = journal.cards[selected];
  const entry = by.get(selected);
  const found = `${entries.length} / ${Object.keys(journal.cards).length}`;

  return (
    <>
      <Background n="bg_notes" />
      <Pane>
        {v.low ? (
          <>
            <Pic n="title" x={x - 6} y={2} w={200} h={46} />
            <Txt x={x + 18} y={14} w={200} z={20} className="bmw-gold">
              {found}
            </Txt>
          </>
        ) : (
          <>
            <Head text={view.w("portraits")} x={x + 18} y={14} w={200} z={20} />
            <Txt
              x={x + lw - 110}
              y={16}
              w={100}
              z={17}
              className="bmw-r bmw-gold"
            >
              {found}
            </Txt>
          </>
        )}
        <div
          ref={listRef}
          className={cn("bmw-dl", { "bmw-low": v.low })}
          style={{
            left: x,
            top: y,
            width: lw,
            height: v.h - y - 14,
            fontSize: fz,
          }}
        >
          {groups.map((group, index) => (
            <div key={group.key} className="bmw-group">
              <button
                type="button"
                className="bmw-tab bmw-cat"
                aria-pressed={index === open}
                disabled={group.got.length === 0}
                onClick={() => {
                  if (index === open) return;
                  setTurned(true);
                  rows.pick(group.got[0]);
                }}
              >
                <Fit n="ctd" />
                <Fit n="grlt" className="bmw-on" />
                <span>{group.name}</span>
                <b>
                  {group.got.length} / {group.total}
                  <i />
                </b>
              </button>
              {index === open && (
                <ScrollBox className={cn("bmw-open", { in: turned })}>
                  <ArrowKeys label={group.name} onKeyDown={rows.onKeyDown}>
                    {group.ids.map((id) =>
                      by.has(id) ? (
                        <button
                          key={id}
                          type="button"
                          className={cn("bmw-row", { pk: rows.popped === id })}
                          aria-pressed={id === selected}
                          onClick={() => rows.pick(id)}
                        >
                          <Fit n="grdk" />
                          <Fit n="rwl" className="bmw-on" />
                          <ShrinkToFitName w={lw - ROW_PADDING}>
                            {view.T(journal.cards[id].n)}
                          </ShrinkToFitName>
                        </button>
                      ) : (
                        <div key={id} className="bmw-row bmw-no">
                          <Fit n="grdk" />
                          <span>{view.t("widget_bmw_unknown")}</span>
                        </div>
                      )
                    )}
                  </ArrowKeys>
                </ScrollBox>
              )}
            </div>
          ))}
        </div>
        <JournalPage
          id={selected ?? null}
          journal={journal}
          x={px}
          y={py}
          h={fh}
          seen={seen}
        />
        {card && entry && (
          <div
            className="bmw-jt"
            style={{ left: dx, top: y + 4, width: dw, height: v.h - y - 22 }}
          >
            <h3>{view.T(card.n)}</h3>
            {view.has("line") && (
              <img className="bmw-ln" src={view.url("line")} alt="" />
            )}
            <ScrollBox className="bmw-jb" tabIndex={0} resetKey={selected}>
              <p className="bmw-poem">{view.T(card.p)}</p>
              <p>{paragraphsOf(storyOf(card, entry).map(view.T))}</p>
            </ScrollBox>
          </div>
        )}
      </Pane>
    </>
  );
}

const useJournal = createGameText(
  { cards: {} } as BmwJournal,
  (value): value is BmwJournal =>
    isRecord(value) &&
    [value.cards, value.ch, value.ring].every(isRecord) &&
    [value.pc, value.q, value.whole].every(Array.isArray)
);

function DiaryCard(props: Readonly<CardProps<DiaryDesign>>) {
  const view = useBmw();
  const journal = useJournal(
    view.base,
    languagePairFile("journal", view.language)
  );
  if (!journal) return <Background n="bg_notes" />;
  if (!Object.keys(journal.cards).length) {
    return (
      <EmptyCard
        icon="guai"
        title={view.t("widget_g_bmw_diary_name")}
        hint={view.t("widget_black_myth_wukong_empty_not_loaded")}
        background="bg_notes"
        width={props.v.w}
        height={props.v.h}
      />
    );
  }
  return <DiaryBody {...props} journal={journal} />;
}

export const BmwDiaryWidget = createBmwWidget<DiaryDesign>({
  type: "g_bmw_diary",
  variants: {
    "4x3": {
      w: 1152,
      h: 536,
      x: 20,
      y: 52,
      lw: 304,
      fz: 17,
      d: [348, 298, 646, 0, 536],
    },
    "3x3": {
      w: 860,
      h: 536,
      x: 12,
      y: 50,
      lw: 246,
      fz: 15,
      d: [274, 186, 450, 0, 536],
    },
    "3x2": {
      w: 860,
      h: 352,
      x: 12,
      y: 44,
      lw: 250,
      fz: 15,
      low: 1,
      d: [282, 236, 525, 0, 352],
    },
    "2x2": { w: 568, h: 352, bars: 1 },
  },
  tall: (height) => ({ w: 400, h: height, tall: true, bars: 1 }),
  empty: {
    icon: "guai",
    title: "widget_bmw_diary_empty",
    hint: "widget_bmw_diary_empty_hint",
    background: "bg_notes",
  },
  isEmpty: (data) => list(record(data.journal).list).length === 0,
  Card: DiaryCard,
});
