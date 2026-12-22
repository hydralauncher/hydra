import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
} from "react";
import cn from "classnames";
import type { WidgetProps } from "../widget-props";
import { HkView, HollowKnightWidget, hkArt } from "./hollow-knight-widget";
import { HK_JOURNAL, HK_NOTES, HK_VSIZE } from "./hollow-knight-game-text";
import { readHkJournal } from "./hollow-knight-data";
import { whole, type HkJournalRow } from "./hollow-knight-text";
import type { HkJournal, HkJournalEntry } from "./hollow-knight-types";
import "./hk-journal.scss";

const DUST_COUNT = 8;
const FIT_MIN_FONT = 12;
const FIT_STEP = 0.5;
const FIT_TOLERANCE = 1;
const NOTES_BY_ID: Record<string, string> = HK_NOTES;
const PARAGRAPH_BREAK = /\n\s*\n/;

type Entries = Map<string, HkJournalEntry>;

const paragraphs = (value: string) =>
  value
    .split(PARAGRAPH_BREAK)
    .map((part, index) => (
      <p key={`${index}-${part.slice(0, 12)}`}>{part.trim()}</p>
    ));

const killsLeft = (entry: HkJournalEntry | undefined) => {
  if (!entry) return 0;
  return (
    whole(entry.killsLeft) ||
    Math.max(0, whole(entry.killsRequired) - whole(entry.kills))
  );
};

const journalStart = (rows: readonly HkJournalRow[], entries: Entries) => {
  const index = rows.findIndex((row) => entries.get(row[3])?.new);
  return index >= 0 ? index : rows.length - 1;
};

const prefersReducedMotion = () =>
  typeof window !== "undefined" &&
  window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;

function usePortrait(src: string) {
  const [shown, setShown] = useState(src);
  useEffect(() => {
    let live = true;
    const pre = new Image();
    pre.src = src;
    const go = () => {
      if (live) setShown(src);
    };
    (pre.decode ? pre.decode() : Promise.resolve()).then(go, go);
    return () => {
      live = false;
    };
  }, [src]);
  return shown;
}

function useJournal(view: HkView) {
  return useMemo(() => {
    const journal = readHkJournal(view.data);
    const entries: Entries = new Map(
      journal.entries.map((entry) => [entry.id, entry])
    );
    const rows = HK_JOURNAL.filter((row) => entries.get(row[3])?.killed);
    return { journal, entries, rows };
  }, [view.data]);
}

const portraitId = (row: HkJournalRow) => `game/journal/portraits/${row[2][0]}`;

const sizeStyle = (key: keyof typeof HK_VSIZE): CSSProperties =>
  ({
    "--u": `calc(100cqw / ${HK_VSIZE[key][0]})`,
    aspectRatio: `${HK_VSIZE[key][0]} / ${HK_VSIZE[key][1]}`,
  }) as CSSProperties;

function Dust() {
  return (
    <div className="dust" aria-hidden="true">
      {Array.from({ length: DUST_COUNT }, (_, index) => (
        <i key={index} />
      ))}
    </div>
  );
}

function Counts({
  view,
  journal,
  className,
}: Readonly<{ view: HkView; journal: HkJournal; className?: string }>) {
  const { text } = view;
  const total = whole(journal.entriesTotal);
  return (
    <dl className={className}>
      <dt>{text.game("ENCOUNTERED", "Encountered")}</dt>
      <dd>
        {whole(journal.entriesCompleted)} / {total}
      </dd>
      <dt>{text.game("COMPLETED", "Completed")}</dt>
      <dd>
        {whole(journal.notesCompleted)} / {total}
      </dd>
    </dl>
  );
}

function Notes({
  view,
  row,
  entry,
}: Readonly<{
  view: HkView;
  row: HkJournalRow;
  entry: HkJournalEntry | undefined;
}>) {
  const { text } = view;
  if (entry?.notes) {
    return (
      <div className="gn">
        {paragraphs(
          text.journalText(row[0], "notes") || NOTES_BY_ID[row[0]] || ""
        )}
      </div>
    );
  }
  return <p className="st no">{text.killLine(killsLeft(entry))}</p>;
}

function Description({
  view,
  row,
}: Readonly<{ view: HkView; row: HkJournalRow }>) {
  return (
    <>{paragraphs(view.text.journalText(row[0], "description") || row[5])}</>
  );
}

function EmptyCopy({
  view,
  journal,
  descClass,
  notesClass,
  markClass,
  hideMark,
}: Readonly<{
  view: HkView;
  journal: HkJournal;
  descClass: string;
  notesClass: string;
  markClass?: string;
  hideMark?: boolean;
}>) {
  const { text } = view;
  return (
    <>
      <div className={descClass}>
        <p>
          {text.ui(
            journal.hasJournal
              ? "No creatures recorded yet."
              : "The journal has not been found."
          )}
        </p>
      </div>
      {markClass ? (
        <img
          className={markClass}
          src={hkArt(view.art, "game/ui/hunter-symbol")}
          alt=""
          hidden={hideMark}
        />
      ) : null}
      <div className={notesClass}>
        <p className="st no">
          {text.ui(
            journal.hasJournal
              ? "Defeat a creature to record it here."
              : "A hunter in Greenpath keeps one for those worthy of the hunt."
          )}
        </p>
      </div>
    </>
  );
}

function JournalFull({ view }: Readonly<{ view: HkView }>) {
  const { text, art } = view;
  const { journal, entries, rows } = useJournal(view);
  const startId = rows[journalStart(rows, entries)]?.[0] ?? "";
  const [selected, setSelected] = useState(startId);
  const listRef = useRef<HTMLUListElement>(null);
  const centeredOnce = useRef(false);

  const row = rows.find((item) => item[0] === selected) ?? rows.at(-1);
  const portrait = usePortrait(row ? hkArt(art, portraitId(row)) : "");

  const center = useCallback((smooth: boolean) => {
    const list = listRef.current;
    const current = list?.querySelector('[aria-pressed="true"]');
    const item = current?.parentElement;
    if (!list || !item) return;
    list.scrollTo({
      top: item.offsetTop - list.clientHeight / 2 + item.offsetHeight / 2,
      behavior: smooth && !prefersReducedMotion() ? "smooth" : "auto",
    });
  }, []);

  useLayoutEffect(() => {
    center(centeredOnce.current);
    centeredOnce.current = true;
  }, [center, row]);

  useEffect(() => {
    const list = listRef.current;
    if (!list) return;
    let lastHeight = 0;
    const observer = new ResizeObserver(() => {
      if (list.clientHeight && list.clientHeight !== lastHeight) {
        lastHeight = list.clientHeight;
        center(false);
      }
    });
    observer.observe(list);
    return () => observer.disconnect();
  }, [center]);

  useEffect(() => {
    const list = listRef.current;
    if (!list) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
      const items = Array.from(
        list.querySelectorAll<HTMLButtonElement>(".jn-item")
      );
      const at = items.indexOf(document.activeElement as HTMLButtonElement);
      const step = event.key === "ArrowDown" ? 1 : -1;
      const next = items[Math.max(0, Math.min(items.length - 1, at + step))];
      if (!next) return;
      event.preventDefault();
      next.focus({ preventScroll: true });
    };
    list.addEventListener("keydown", onKeyDown);
    return () => list.removeEventListener("keydown", onKeyDown);
  }, []);

  const label = text.ui(
    "Hollow Knight Hunter's Journal: {0} recorded",
    rows.length
  );

  return (
    <section className="hk card-journal" aria-label={label}>
      <div className={cn("screen jn-screen", { "is-empty": !row })}>
        <div className="haze" aria-hidden="true" />
        <Dust />
        <img
          className="corner tl"
          src={hkArt(art, "ui/corner-top-left")}
          alt=""
        />
        <img
          className="corner tr"
          src={hkArt(art, "ui/corner-top-left")}
          alt=""
        />
        <img
          className="corner bl"
          src={hkArt(art, "ui/corner-bottom-left")}
          alt=""
        />
        <img
          className="corner br"
          src={hkArt(art, "ui/corner-bottom-left")}
          alt=""
        />
        <header className="crown">
          <h1>{text.extra("PANE_JOURNAL")}</h1>
          <img
            className="crown-orn"
            src={hkArt(art, "ui/ornament-top")}
            alt=""
          />
        </header>
        <div className="jn-list-wrap">
          <ul className="jn-list" ref={listRef}>
            {rows.map((item) => {
              const name = text.journalName(item);
              return (
                <li key={item[0]} className="hk-tw">
                  <button
                    type="button"
                    className="jn-item"
                    aria-pressed={item[0] === row?.[0]}
                    aria-label={name}
                    onClick={() => setSelected(item[0])}
                    onFocus={() => setSelected(item[0])}
                  >
                    <img
                      src={hkArt(art, `game/journal/icons/${item[2][0]}`)}
                      alt=""
                      draggable={false}
                    />
                    <span>{name}</span>
                  </button>
                  <span className="hk-tp">
                    <b>{name}</b>
                  </span>
                </li>
              );
            })}
          </ul>
        </div>
        <div className="jn-line l" aria-hidden="true" />
        <div className="jn-line r" aria-hidden="true" />
        <div className="jn-stage" aria-hidden="true">
          {row ? (
            <img src={portrait} alt="" draggable={false} />
          ) : (
            <img
              className="is-emblem"
              src={hkArt(art, "game/ui/hunter-mark-emblem")}
              alt=""
              draggable={false}
            />
          )}
        </div>
        <aside className="jn-text" aria-live="polite">
          <h3 className="jn-name">
            {row ? text.journalName(row) : text.extra("INV_NAME_JOURNAL")}
          </h3>
          {row ? (
            <>
              <div className="jn-desc">
                <Description view={view} row={row} />
              </div>
              <img
                className="jn-mark"
                src={hkArt(art, "game/ui/hunter-symbol")}
                alt=""
              />
              <div className="jn-notes">
                <Notes view={view} row={row} entry={entries.get(row[3])} />
              </div>
            </>
          ) : (
            <EmptyCopy
              view={view}
              journal={journal}
              descClass="jn-desc"
              notesClass="jn-notes"
              markClass="jn-mark"
            />
          )}
        </aside>
        {journal.hasJournal ? (
          <Counts view={view} journal={journal} className="jn-counts" />
        ) : null}
        <img
          className="jn-base"
          src={hkArt(art, "ui/ornament-bottom")}
          alt=""
        />
      </div>
    </section>
  );
}

function JournalEntry({ view }: Readonly<{ view: HkView }>) {
  const { text, art } = view;
  const { journal, entries, rows } = useJournal(view);
  const [index, setIndex] = useState(() => journalStart(rows, entries));
  const textRef = useRef<HTMLDivElement>(null);
  const [clipped, setClipped] = useState(false);

  const count = rows.length;
  const at = count ? ((index % count) + count) % count : 0;
  const row = rows[at];
  const portrait = usePortrait(row ? hkArt(art, portraitId(row)) : "");
  const entry = row ? entries.get(row[3]) : undefined;
  let notesLine = "";
  if (row) {
    notesLine = entry?.notes
      ? text.journalText(row[0], "notes") || NOTES_BY_ID[row[0]] || ""
      : text.killLine(killsLeft(entry));
  }

  const turn = (step: number) => setIndex(at + step);

  useLayoutEffect(() => {
    const box = textRef.current;
    if (!box || !row) return;
    const overflows = () => box.scrollHeight > box.clientHeight + FIT_TOLERANCE;
    const shrink = () => {
      let size = Number.parseFloat(getComputedStyle(box).fontSize);
      while (overflows() && size > FIT_MIN_FONT) {
        size -= FIT_STEP;
        box.style.fontSize = `${size}px`;
      }
    };
    const fit = () => {
      box.style.fontSize = "";
      box.classList.remove("is-tight");
      shrink();
      if (overflows()) {
        box.style.fontSize = "";
        box.classList.add("is-tight");
        shrink();
      }
      setClipped(overflows());
    };
    fit();
    document.fonts?.ready.then(fit, () => undefined);
  }, [row, text.lang]);

  const sectionRef = useRef<HTMLElement>(null);

  useEffect(() => {
    const section = sectionRef.current;
    if (!section) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (count < 2) return;
      if (event.key !== "ArrowRight" && event.key !== "ArrowLeft") return;
      event.preventDefault();
      setIndex(at + (event.key === "ArrowRight" ? 1 : -1));
    };
    section.addEventListener("keydown", onKeyDown);
    return () => section.removeEventListener("keydown", onKeyDown);
  }, [count, at]);

  const label = text.ui(
    "Hollow Knight Hunter's Journal: {0} recorded",
    rows.length
  );
  const name = row ? text.journalName(row) : text.extra("INV_NAME_JOURNAL");

  return (
    <section
      ref={sectionRef}
      className="hk v-card v-journal-entry"
      aria-label={label}
    >
      <div
        className={cn("screen vs jn-screen je-screen", { "is-empty": !row })}
        style={sizeStyle("journal~entry")}
      >
        <div className="haze" aria-hidden="true" />
        <Dust />
        <img className="vc tl" src={hkArt(art, "ui/corner-top-left")} alt="" />
        <img className="vc tr" src={hkArt(art, "ui/corner-top-left")} alt="" />
        <img
          className="vc bl"
          src={hkArt(art, "ui/corner-bottom-left")}
          alt=""
        />
        <img
          className="vc br"
          src={hkArt(art, "ui/corner-bottom-left")}
          alt=""
        />
        <header className="vb-crown">
          <h1>{text.extra("PANE_JOURNAL")}</h1>
          <img src={hkArt(art, "ui/ornament-top")} alt="" />
        </header>
        <div className="je-stage">
          {row ? (
            <img src={portrait} alt="" draggable={false} />
          ) : (
            <img
              className="is-emblem"
              src={hkArt(art, "game/ui/hunter-mark-emblem")}
              alt=""
              draggable={false}
            />
          )}
        </div>
        {count > 1 ? (
          <>
            <button
              type="button"
              className="je-arrow prev"
              aria-label={text.ui("Previous")}
              onClick={() => turn(-1)}
            >
              <img src={hkArt(art, "ui/side-fleur")} alt="" />
            </button>
            <button
              type="button"
              className="je-arrow next"
              aria-label={text.ui("Next")}
              onClick={() => turn(1)}
            >
              <img src={hkArt(art, "ui/side-fleur")} alt="" />
            </button>
          </>
        ) : null}
        <div
          ref={textRef}
          className={cn("je-text", { "hk-tw": row })}
          aria-live="polite"
        >
          <h3 className="je-name">{name}</h3>
          {row ? (
            <>
              <div className="je-desc">
                <Description view={view} row={row} />
              </div>
              <img
                className="je-mark"
                src={hkArt(art, "game/ui/hunter-symbol")}
                alt=""
              />
              <div className="je-notes">
                <Notes view={view} row={row} entry={entries.get(row[3])} />
              </div>
              <span className="hk-tp">
                <b>{name}</b>
                {clipped ? (
                  <small>
                    {text.journalText(row[0], "description") || row[5]}
                  </small>
                ) : null}
                {notesLine ? <small>{notesLine}</small> : null}
                <small>
                  {text.game("ENCOUNTERED", "Encountered")}{" "}
                  {whole(journal.entriesCompleted)} /{" "}
                  {whole(journal.entriesTotal)} ·{" "}
                  {text.game("COMPLETED", "Completed")}{" "}
                  {whole(journal.notesCompleted)} /{" "}
                  {whole(journal.entriesTotal)}
                </small>
              </span>
            </>
          ) : (
            <EmptyCopy
              view={view}
              journal={journal}
              descClass="je-desc"
              notesClass="je-notes"
              markClass="je-mark"
              hideMark
            />
          )}
        </div>
        <p className="je-count">{row ? `${at + 1} / ${count}` : ""}</p>
      </div>
    </section>
  );
}

function JournalCount({ view }: Readonly<{ view: HkView }>) {
  const { text, art } = view;
  const journal = readHkJournal(view.data);
  const total = whole(journal.entriesTotal);
  const title = text.extra("INV_NAME_JOURNAL");
  const encountered = `${text.game("ENCOUNTERED", "Encountered")} ${whole(journal.entriesCompleted)} / ${total}`;
  const completed = `${text.game("COMPLETED", "Completed")} ${whole(journal.notesCompleted)} / ${total}`;
  const label = `Hollow Knight · ${title}: ${
    journal.hasJournal ? `${encountered}, ${completed}` : text.ui("Not found")
  }`;
  let body: ReactNode;
  if (journal.hasJournal) {
    body = <Counts view={view} journal={journal} />;
  } else {
    body = <p className="jc-none">{text.ui("Not found")}</p>;
  }
  return (
    <section className="hk v-card v-journal-count hk-tw" aria-label={label}>
      <div
        aria-hidden="true"
        className={cn("screen vs jc-screen", {
          "is-none": !journal.hasJournal,
        })}
        style={sizeStyle("journal~count")}
      >
        <div className="haze" aria-hidden="true" />
        <Dust />
        <img
          className="jc-mark"
          src={hkArt(art, "game/ui/hunter-mark-emblem")}
          alt=""
        />
        <div className="jc-body">
          <h2>{title}</h2>
          {body}
        </div>
      </div>
      <span className="hk-tp" aria-hidden="true">
        <b>{title}</b>
        {journal.hasJournal ? (
          <>
            <small>{encountered}</small>
            <small>{completed}</small>
          </>
        ) : (
          <small>{text.ui("Not found")}</small>
        )}
      </span>
    </section>
  );
}

function Card({ view }: Readonly<{ view: HkView }>) {
  if (view.variant === "entry") return <JournalEntry view={view} />;
  if (view.variant === "count") return <JournalCount view={view} />;
  return <JournalFull view={view} />;
}

export function HkJournalWidget(props: Readonly<WidgetProps>) {
  return (
    <HollowKnightWidget
      {...props}
      type="g_hk_journal"
      render={(view) => <Card view={view} />}
    />
  );
}
