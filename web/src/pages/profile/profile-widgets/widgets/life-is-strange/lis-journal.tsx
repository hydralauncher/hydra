import type { LisData, LisText, JournalPage, PageText } from "./lis-game-text";
import { readJournal } from "./lis-data";
import { sceneIndex } from "./lis-lookup";
import { noteWidth, paperOffset, readingDesk, type Desk } from "./lis-geometry";
import { lisWidget, useLisView, type LisView } from "./lis-widget";
import {
  Arrow,
  Art,
  Book,
  BookStand,
  Cover,
  Empty,
  Fade,
  Note,
  Pen,
  Scratch,
  usePage,
} from "./lis-parts";

const PAGE_SCALE = 0.374;
const GAME_UNIT = 1.5;
const GAME_CENTER = { x: 960, y: 540 };
const FIT_TOTAL_PX = 30;
const FIT_ENTRIES_PX = 26;
const FIT_CHAPTER_PX = 13;

type Journal = ReturnType<typeof readJournal>;

interface Page extends JournalPage {
  shown: PageText[];
}

const DIARY = /^Diary_(E\d_\d[A-Z])_/;
const SCENE_AFTER: Record<string, string> = {
  E1_2A_REWINDED: "E1_3A",
  E1_5A_ChloeRoom_LD_ButterflyPictureGiven: "E1_5B",
  E2_1A_VicPhotoTaken: "E2_1B",
};
const ROOM = "E2_1A_MaxRoom_LD_Room";
const NO_KISS = "E5_7A_DontkissChloe";
const KISS = "E5_7A_kissChloe";

const roomOf = (choices: Journal["choices"]) => {
  if (choices.E1_MAJ_1 === "DenounceNathan") return "SackedByNathan";
  if (choices.E1_MAJ_2 === "VictoriaPicture") return "SackedByVictoria";
  return "Clean";
};

function visiblePages(data: LisData, value: Journal): Page[] {
  const reached = new Set(
    value.scenes.map((scene) => data.scn[sceneIndex(data, scene)]?.[1])
  );
  const moments = new Set(value.moments);
  const on = (flag: string) => {
    const diary = DIARY.exec(flag);
    if (diary) return reached.has(diary[1]);
    if (SCENE_AFTER[flag]) return reached.has(SCENE_AFTER[flag]);
    if (flag.startsWith(ROOM)) {
      return flag === `${ROOM}${roomOf(value.choices)}`;
    }
    if (flag === NO_KISS) return !moments.has(KISS);
    const known = data.fk[flag];
    return known ? value.choices[known[0]] === known[1] : moments.has(flag);
  };
  const visible = (needs: string[], hides: string[]) =>
    needs.every(on) && !hides.some(on);
  return data.pages
    .map((page) => ({
      ...page,
      o: page.o.filter((item) => visible(item[5], item[6])),
      shown: page.t.filter((item) => visible(item[5], item[6])),
    }))
    .filter((page) => page.shown.length);
}

export function Spread({
  items,
  words,
  offset,
}: Readonly<{
  items: [string, number, number, number, number, ...unknown[]][];
  words: LisText["j"];
  offset: number;
}>) {
  return (
    <>
      {items.map(([id, x, y, rotate, width]) => {
        const top = ((GAME_CENTER.y + y * GAME_UNIT) * PAGE_SCALE).toFixed(1);
        return (
          <div
            key={id}
            className="lis-jt"
            data-top={top}
            style={{
              left: (GAME_CENTER.x + x * GAME_UNIT) * PAGE_SCALE - offset,
              top: Number(top),
              width: width ? width * GAME_UNIT * PAGE_SCALE : undefined,
              whiteSpace: width ? undefined : "pre",
              rotate: rotate ? `${rotate}deg` : undefined,
            }}
          >
            {words[id] ?? ""}
          </div>
        );
      })}
    </>
  );
}

const half = (item: PageText) => (item[1] < -1 ? 0 : 1);

function Sheet({
  page,
  offset,
  side,
}: Readonly<{ page: Page; offset: number; side?: number }>) {
  const { text } = useLisView();
  return (
    <div className="lis-sh">
      <Art
        id={`j${page.e}_${page.n}`}
        className="lis-ov"
        style={{ left: -offset }}
      />
      {page.o.map(([art, x, y, w, h]) => (
        <Art
          key={`${art}-${x}-${y}`}
          id={art}
          className="lis-st"
          style={{
            left: x * PAGE_SCALE - offset,
            top: y * PAGE_SCALE,
            width: w * PAGE_SCALE,
            height: h * PAGE_SCALE,
          }}
        />
      ))}
      <Spread
        items={
          side === undefined
            ? page.shown
            : page.shown.filter((item) => half(item) === side)
        }
        words={text.j}
        offset={offset}
      />
    </div>
  );
}

function PageNumber({
  page,
  pages,
  side,
}: Readonly<{ page: number; pages: number; side?: number }>) {
  const { t } = useLisView();
  return (
    <div className="lis-pn lis-pj">
      <span>{t("widget_lis_page", { page, pages })}</span>
      {side !== undefined && (
        <i className="lis-hb">
          <span className="lis-sr">{`${side + 1}/2`}</span>
          <i className={side ? undefined : "lis-y"} />
          <i className={side ? "lis-y" : undefined} />
        </i>
      )}
    </div>
  );
}

export function Corners({
  index,
  length,
  onGo,
}: Readonly<{
  index: number;
  length: number;
  onGo: (step: number) => void;
}>) {
  return (
    <div className="lis-cr">
      <Arrow step={-1} disabled={index <= 0} onGo={onGo} />
      <Arrow step={1} disabled={index >= length - 1} onGo={onGo} />
    </div>
  );
}

function EntriesNote({
  desk,
  entries,
  episode,
}: Readonly<{ desk: Desk; entries: number; episode?: number }>) {
  const { t, n, text } = useLisView();
  return (
    <Note desk={desk}>
      <div className="lis-jt0">
        <Pen />
        <b className="lis-big lis-wob" data-fit={FIT_ENTRIES_PX}>
          {n(entries)}
        </b>
        <span className="lis-lab">{t("widget_lis_entries")}</span>
      </div>
      {episode !== undefined && (
        <div className="lis-snaps">
          <Fade id={`${episode}`}>
            {episode ? (
              <div className="lis-snap">
                <div className="lis-mi">
                  <Art id={`e${episode}`} />
                </div>
                <b data-fit={FIT_CHAPTER_PX}>{text.ept[episode - 1]}</b>
                <small>{t("widget_lis_episode", { number: episode })}</small>
              </div>
            ) : (
              <div className="lis-snap lis-me">
                <Art id="c_max" />
              </div>
            )}
          </Fade>
        </div>
      )}
    </Note>
  );
}

function SpreadJournal({
  desk,
  pages,
  entries,
}: Readonly<{ desk: Desk; pages: Page[]; entries: number }>) {
  const [index, go] = usePage(pages.length - 1, pages.length);
  const page = pages[index];
  return (
    <>
      <EntriesNote desk={desk} entries={entries} episode={page.e} />
      <BookStand desk={desk}>
        <Fade id={`${index}`}>
          <Book desk={desk} seed={2}>
            <Sheet page={page} offset={0} />
          </Book>
          <PageNumber page={index + 1} pages={pages.length} />
        </Fade>
        <Corners index={index} length={pages.length} onGo={go} />
      </BookStand>
    </>
  );
}

const pageHalves = (pages: Page[]) =>
  pages.flatMap((page, at) =>
    [0, 1]
      .filter((side) => page.shown.some((item) => half(item) === side))
      .map((side) => ({ page, side, at }))
  );

function PageJournal({
  desk,
  pages,
  entries,
}: Readonly<{ desk: Desk; pages: Page[]; entries: number }>) {
  const halves = pageHalves(pages);
  const [index, go] = usePage(halves.length - 1, halves.length);
  const { page, side, at } = halves[index];
  const offset = paperOffset(desk, side);
  return (
    <>
      <EntriesNote desk={desk} entries={entries} episode={page.e} />
      <BookStand desk={desk}>
        <Fade id={`${index}`}>
          <Book desk={desk} seed={3} offset={offset}>
            <Sheet page={page} offset={offset} side={side} />
          </Book>
          <PageNumber page={at + 1} pages={pages.length} side={side} />
        </Fade>
        <Corners index={index} length={halves.length} onGo={go} />
      </BookStand>
    </>
  );
}

function JournalCard({
  value,
  view,
}: Readonly<{ value: Journal; view: LisView }>) {
  const { z, w, t, n, data } = view;
  if (z === "1x1") {
    return (
      <>
        <Scratch kind={2} />
        <div className="lis-jc">
          <Pen />
          <b className="lis-big lis-wob" data-fit={FIT_TOTAL_PX}>
            {n(value.entries)}
          </b>
          <span className="lis-lab">{t("widget_lis_entries")}</span>
        </div>
      </>
    );
  }
  const pages = visiblePages(data, value);
  if (!pages.length) return <Empty />;
  const desk = readingDesk(w);
  const Reader = desk.spread ? SpreadJournal : PageJournal;
  return (
    <Cover
      back={
        <>
          <EntriesNote desk={desk} entries={value.entries} />
          <BookStand desk={desk}>
            <Book
              desk={desk}
              seed={desk.spread ? 2 : 3}
              offset={desk.spread ? 0 : paperOffset(desk, 1)}
            />
          </BookStand>
        </>
      }
      shape={desk.spread ? "spread" : "col"}
      inset={noteWidth(w, desk)}
      title={t("widget_lis_journal")}
      note={t("widget_lis_spoilers")}
    >
      <Reader desk={desk} pages={pages} entries={value.entries} />
    </Cover>
  );
}

export const LisJournalWidget = lisWidget({
  type: "g_lis_journal",
  read: readJournal,
  render: (value, view) => <JournalCard value={value} view={view} />,
});
