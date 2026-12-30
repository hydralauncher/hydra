import {
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent,
} from "react";
import cn from "classnames";
import { mapRecords, type Raw } from "../slot-game/raw-read";
import { amount, readText, VIRTUE_ICONS, VIRTUES } from "./metaphor-data";
import {
  Boil,
  Digits,
  FitSprite,
  Grain,
  Sprite,
  spriteSize,
  Word,
} from "./metaphor-parts";
import { TipCard } from "./metaphor-tips";
import { dragBar } from "./metaphor-drag";
import { gameName, pick, two, type MetaphorView } from "./metaphor-view";
import { WIDE_WIDTH } from "./metaphor-view";
import { metaphorWidget } from "./metaphor-widget";
import type { MetaphorQuestText } from "./metaphor-text";

const STATUSES = ["in_progress", "ready_to_report", "completed", "skipped"];
const MARKS = ["q:prog", "q:rep", "q:done", "q:exp"];
const STATE_WORDS = ["acc", "rep", "done", "exp"];
const ORDER = [1, 0, 2, 3];
const DONE = 2;
const ROW = 36;
const PAGE = 3;

const readLog = (data: Raw) => {
  const quests = mapRecords(data.quests, (item) => {
    const status = STATUSES.indexOf(readText(item, "status"));
    return status < 0
      ? null
      : {
          id: amount(item, "id"),
          name: readText(item, "name"),
          status,
          step: amount(item, "step"),
          acceptedMonth: amount(item, "acceptedMonth"),
          acceptedDay: amount(item, "acceptedDay"),
        };
  });
  const when = (q: (typeof quests)[number]) =>
    q.acceptedMonth * 40 + q.acceptedDay;
  quests.sort(
    (a, b) =>
      ORDER.indexOf(a.status) - ORDER.indexOf(b.status) ||
      when(b) - when(a) ||
      b.id - a.id
  );
  return { month: amount(data, "month"), day: amount(data, "day"), quests };
};

type Log = ReturnType<typeof readLog>;
type Quest = Log["quests"][number];

const word = (view: MetaphorView, key: string) =>
  pick(view, view.data.questText[key]);

const titleOf = (view: MetaphorView, quest: Quest) =>
  pick(view, view.data.quests[quest.id]?.n) || gameName(view, quest.name);

const journalOf = (
  view: MetaphorView,
  entry: MetaphorQuestText,
  step: number
) => {
  const steps = Object.keys(entry.t)
    .map(Number)
    .sort((a, b) => a - b);
  const reached = steps.filter((s) => s <= step).pop() ?? steps[0];
  return pick(view, entry.t[reached]);
};

function Journal({ text }: Readonly<{ text: string }>) {
  return (
    <>
      {text.split(/(\{\d[^}]*\})/).map((part, i) => {
        const mark = /^\{(\d)([^}]*)\}$/.exec(part);
        return mark ? (
          <em key={i} className={`mf-c${mark[1]}`}>
            {mark[2]}
          </em>
        ) : (
          part
        );
      })}
    </>
  );
}

function daysLeft(view: MetaphorView, log: Log, month: number, day: number) {
  let current = log.month;
  let date = log.day;
  if (!current || month * 40 + day < current * 40 + date) return -1;
  let count = 0;
  while ((current !== month || date !== day) && count < 400) {
    date += 1;
    count += 1;
    if (date > (view.data.days[current - 1] ?? 30)) {
      date = 1;
      current = current === 12 ? 1 : current + 1;
    }
  }
  return count;
}

function Padded({
  view,
  value,
  length,
  h,
  commas = [],
}: Readonly<{
  view: MetaphorView;
  value: number;
  length: number;
  h: number;
  commas?: number[];
}>) {
  const digits = String(value).padStart(length, "0");
  const zeros = digits.length - String(value).length;
  return (
    <>
      {Array.from(digits).map((digit, i) => (
        <span key={i} className={cn({ "mf-z9": i < zeros })}>
          <Sprite view={view} id={`rn:${digit}`} h={h} />
          {commas.includes(i) && <b>,</b>}
        </span>
      ))}
    </>
  );
}

const iconRoom = (view: MetaphorView, icon: string) => {
  const size = spriteSize(view, `i:${icon}`);
  return Math.round(105 - (size ? (15 * size.w) / size.h : 15));
};

function Reward({
  view,
  entry,
  cleared,
}: Readonly<{
  view: MetaphorView;
  entry: MetaphorQuestText;
  cleared: boolean;
}>) {
  const item = entry.i ? view.data.rewards[entry.i[0]] : undefined;
  const virtue = entry.v === undefined ? "" : VIRTUE_ICONS[entry.v];
  if (!item && !virtue && !entry.m) return null;
  const help = item ? pick(view, item[2]) : "";
  const [before, after] = word(view, "inc").split("{}");
  return (
    <div className="mf-rw9">
      <Sprite view={view} id="q:chest" h={62} className="mf-ch9" />
      <span className="mf-rl9">
        <FitSprite
          view={view}
          id={cleared ? "q:get" : "q:reward"}
          w={128}
          h={18}
        />
      </span>
      <i className="mf-gl9" />
      <i className="mf-gd9" />
      <div className="mf-ri9">
        {item && entry.i && (
          <div className={cn("mf-i9", { "mf-host": help })}>
            <Sprite view={view} id={`i:${item[0]}`} h={15} className="mf-ic9" />
            <b data-mw={iconRoom(view, item[0])}>{pick(view, item[1])}</b>
            <span className="mf-x9">
              ×<Padded view={view} value={entry.i[1]} length={2} h={14} />
            </span>
            {help && (
              <TipCard
                view={view}
                kind="mf-kq"
                title={pick(view, item[1])}
                art={<Sprite view={view} id={`i:${item[0]}`} h={110} />}
              >
                <span className="mf-p">{help}</span>
              </TipCard>
            )}
          </div>
        )}
        {virtue && (
          <div className="mf-i9 mf-v">
            <Sprite view={view} id={`v:${virtue}`} h={17} className="mf-ic9" />
            <b data-mw={138}>
              {before}
              <em>
                {view.t(`widget_metaphor_virtue_${VIRTUES[entry.v ?? 0]}`)}
              </em>
              {after}
            </b>
          </div>
        )}
        {entry.m ? (
          <div className="mf-i9 mf-m">
            <Sprite view={view} id="cmon" h={14} className="mf-ic9" />
            <span className="mf-dg">
              <Padded
                view={view}
                value={entry.m}
                length={7}
                h={15}
                commas={[0, 3]}
              />
            </span>
          </div>
        ) : null}
      </div>
    </div>
  );
}

function Deadline({
  view,
  log,
  entry,
}: Readonly<{ view: MetaphorView; log: Log; entry: MetaphorQuestText }>) {
  const left = entry.d ? daysLeft(view, log, entry.d[0], entry.d[1]) : -1;
  return (
    <div className="mf-dl9">
      <span>
        <FitSprite view={view} id="q:limit" w={110} h={12} />
      </span>
      {entry.d ? (
        <>
          <div className="mf-dd9">
            <Digits
              view={view}
              value={`${two(entry.d[0])}/${two(entry.d[1])}`}
              set="rn"
              h={24}
            />
          </div>
          {left >= 0 && (
            <div className="mf-lf9">
              <b data-mw={78}>{word(view, "dl")}</b>
              <Padded view={view} value={left} length={3} h={12} />
            </div>
          )}
        </>
      ) : (
        <p>{word(view, "nd")}</p>
      )}
    </div>
  );
}

function Detail({
  view,
  log,
  quest,
}: Readonly<{ view: MetaphorView; log: Log; quest: Quest }>) {
  const entry = view.data.quests[quest.id];
  const cleared = quest.status === DONE;
  return (
    <>
      <div className="mf-tb9">
        <Sprite view={view} id="q:brush" h={24} className="mf-br9" />
        <Sprite
          view={view}
          id={entry?.c === 5 ? "q:cats" : "q:cat"}
          h={24}
          className="mf-ct9"
        />
        {entry && (
          <span className="mf-cn9">
            <b data-mw={62}>{pick(view, view.data.questKinds[entry.c])}</b>
          </span>
        )}
        <b className="mf-tn9" data-mw={190}>
          {titleOf(view, quest)}
        </b>
      </div>
      {entry && (
        <>
          <div className="mf-bd9" data-mh={cleared ? 96 : 80}>
            <Journal text={journalOf(view, entry, quest.step)} />
          </div>
          <div className={cn("mf-bx9", { "mf-c": cleared })}>
            {!cleared && <Deadline view={view} log={log} entry={entry} />}
            <div
              className="mf-rk9"
              role="img"
              aria-label={`${view.t("widget_metaphor_rank")} ${entry.r}/10`}
            >
              <span>
                <FitSprite view={view} id="q:rankw" w={110} h={12} />
              </span>
              <div className="mf-rf9">
                <Sprite view={view} id="q:rank" h={45} />
                {Array.from({ length: entry.r }, (_, i) => (
                  <i key={i} style={{ "--mf-n": i } as CSSProperties}>
                    <Sprite view={view} id={cleared ? "q:rw" : "q:rg"} h={17} />
                  </i>
                ))}
              </div>
            </div>
          </div>
          <Reward view={view} entry={entry} cleared={cleared} />
        </>
      )}
    </>
  );
}

function Backdrop({
  view,
  empty,
  cleared,
}: Readonly<{ view: MetaphorView; empty: boolean; cleared: boolean }>) {
  const splash = cleared ? "q:clear" : "q:start";
  const size = spriteSize(
    view,
    view.isPt && view.data.sprites[`${splash}@pt-BR`]
      ? `${splash}@pt-BR`
      : splash
  );
  const width = size ? Math.min(352, size.w / 2) : 0;
  return (
    <>
      <Grain />
      <i className="mf-sh9" />
      <div className="mf-ar9">
        <span className="mf-k0">
          <Sprite view={view} id="q:ink0" h={311.5} />
        </span>
        <span className="mf-k1">
          <Sprite view={view} id="q:ink1" h={311.5} />
        </span>
        <span className="mf-cc9">
          <Sprite view={view} id="q:circ" h={255} />
        </span>
      </div>
      <i className="mf-sl9" />
      <i className="mf-hl9" />
      <span className="mf-ac9">
        <Sprite view={view} id="q:arc" h={416} />
      </span>
      <div className="mf-wd9">
        {empty ? (
          <span className="mf-wk9 mf-q">
            <Word view={view} word="quest" h={52} />
          </span>
        ) : (
          size && (
            <span key={splash} className="mf-wk9">
              <Sprite view={view} id={splash} h={(size.h * width) / size.w} />
            </span>
          )
        )}
      </div>
    </>
  );
}

function QuestBoard({ view, log }: Readonly<{ view: MetaphorView; log: Log }>) {
  const narrow = view.variant === "narrow";
  const [selected, setSelected] = useState(0);
  const [top, setTop] = useState(0);
  const [hovered, setHovered] = useState(-1);
  const list = useRef<HTMLDivElement>(null);
  const { quests } = log;
  const width = narrow ? 348 : Math.max(708, view.box.w);
  const listWidth = width - 508;
  const offset = (view.box.w - width) / 2;

  if (!quests.length) {
    return (
      <div className={cn("mf-tl mf-qs9 mf-e9", { "mf-narrow": narrow })}>
        <div className="mf-stage" style={{ left: offset, width }}>
          <Backdrop view={view} empty cleared={false} />
          <div className="mf-epl">
            <Boil view={view} h={46} className="mf-epb" />
            <b data-mw={narrow ? 250 : 300}>{word(view, "none")}</b>
          </div>
        </div>
      </div>
    );
  }

  const rows = 8;
  const last = quests.length - 1;
  const current = Math.min(selected, last);
  const quest = quests[current];
  const cleared = quest.status === DONE;
  const maxTop = Math.max(0, quests.length - rows);
  const first = Math.min(top, maxTop);
  const scroll = (to: number) => setTop(Math.max(0, Math.min(maxTop, to)));
  const select = (to: number) => {
    const next = Math.max(0, Math.min(last, to));
    setSelected(next);
    if (next > first + rows - 1) scroll(next - rows + 1);
    else if (next < first) scroll(next);
  };
  const onKey = (event: KeyboardEvent) => {
    const moves: Record<string, number> = {
      ArrowDown: current + 1,
      ArrowUp: current - 1,
      PageDown: current + rows,
      PageUp: current - rows,
      Home: 0,
      End: last,
    };
    if (!(event.key in moves)) return;
    event.preventDefault();
    select(moves[event.key]);
  };
  const thumb = Math.max(18, (rows / quests.length) * rows * ROW);
  const counts = ORDER.map((status) => ({
    status,
    total: quests.filter((q) => q.status === status).length,
  })).filter((entry) => entry.total);
  const brush = spriteSize(view, "br:m1");

  return (
    <div
      className={cn("mf-tl mf-qs9", {
        "mf-clr": cleared,
        "mf-narrow": narrow,
      })}
      tabIndex={view.isEditing ? undefined : 0}
      role="listbox"
      aria-label={view.t("widget_metaphor_quests")}
      onKeyDown={onKey}
    >
      <div className="mf-stage" style={{ left: offset, width }}>
        <Backdrop view={view} empty={false} cleared={cleared} />
        <span className="mf-sp9">
          <Sprite view={view} id="q:plate" h={15} />
          <b data-mw={84}>{word(view, STATE_WORDS[quest.status])}</b>
        </span>
        <div key={quest.id} className="mf-dt9 mf-go" aria-live="polite">
          <Detail view={view} log={log} quest={quest} />
        </div>
        <div className="mf-hd9">
          {counts.map((entry) => (
            <span
              key={entry.status}
              role="img"
              aria-label={`${word(view, STATE_WORDS[entry.status])} ${entry.total}`}
            >
              <Sprite view={view} id={MARKS[entry.status]} h={14} />
              <Digits view={view} value={entry.total} set="rn" h={17} />
            </span>
          ))}
        </div>
        {narrow ? (
          <div className="mf-pager">
            {[-1, 1].map((by) => (
              <button
                key={by}
                type="button"
                className={by < 0 ? "mf-ab9 mf-up" : "mf-ab9 mf-dn"}
                aria-label={view.t(
                  by < 0 ? "widget_metaphor_previous" : "widget_metaphor_next"
                )}
                onClick={() => select(current + by)}
              />
            ))}
            <span>
              {current + 1}/{quests.length}
            </span>
          </div>
        ) : (
          <>
            <div
              ref={list}
              className="mf-vw9"
              onWheel={(event) => scroll(first + Math.sign(event.deltaY))}
            >
              <div
                className="mf-ls9"
                style={{ transform: `translateY(${-first * ROW}px)` }}
                onPointerLeave={() => setHovered(-1)}
              >
                {hovered >= 0 && (
                  <span
                    className="mf-cu9"
                    style={{ transform: `translateY(${hovered * ROW}px)` }}
                  >
                    <Boil
                      view={view}
                      h={50}
                      className="mf-cb9"
                      style={
                        {
                          "--mf-sx": brush
                            ? (
                                (listWidth * 1.09) /
                                ((brush.w * 50) / brush.h)
                              ).toFixed(2)
                            : 1,
                        } as CSSProperties
                      }
                    />
                  </span>
                )}
                {quests.map((row, i) => (
                  <button
                    key={row.id}
                    type="button"
                    role="option"
                    tabIndex={-1}
                    aria-selected={i === current}
                    className={cn("mf-r9", `mf-s${row.status}`, {
                      "mf-on": i === hovered,
                    })}
                    aria-label={`${titleOf(view, row)}, ${word(view, STATE_WORDS[row.status])}`}
                    onPointerEnter={() => setHovered(i)}
                    onClick={() => select(i)}
                  >
                    <span className="mf-ik9">
                      <Sprite view={view} id={MARKS[row.status]} h={14} />
                    </span>
                    <span className="mf-nm9" data-mh={30}>
                      {titleOf(view, row)}
                    </span>
                  </button>
                ))}
              </div>
            </div>
            {quests.length > rows && (
              <>
                <span
                  className="mf-sb9"
                  {...dragBar((part) => scroll(Math.round(part * maxTop)))}
                >
                  <i
                    style={{
                      height: thumb,
                      top: ((rows * ROW - thumb) * first) / Math.max(1, maxTop),
                    }}
                  />
                </span>
                {[-1, 1].map((by) => (
                  <button
                    key={by}
                    type="button"
                    tabIndex={-1}
                    className={by < 0 ? "mf-ab9 mf-up" : "mf-ab9 mf-dn"}
                    aria-label={view.t(
                      by < 0
                        ? "widget_metaphor_previous"
                        : "widget_metaphor_next"
                    )}
                    onClick={() => scroll(first + by * PAGE)}
                  />
                ))}
              </>
            )}
          </>
        )}
      </div>
    </div>
  );
}

export const MetaphorQuestsWidget = metaphorWidget({
  type: "g_metaphor_quests",
  variant: (_size, width) =>
    width >= WIDE_WIDTH
      ? { name: "wide", w: 708, h: 348 }
      : { name: "narrow", w: 348, h: 348 },
  read: readLog,
  summary: (log, view) =>
    `${view.t("widget_metaphor_quests")}: ${log.quests.length}`,
  render: (log, view) => <QuestBoard view={view} log={log} />,
  hasControls: true,
});
