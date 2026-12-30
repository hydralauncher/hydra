import { useState, type CSSProperties } from "react";
import type { LisData } from "./lis-game-text";
import {
  readPhotos,
  EPISODES,
  PHOTOS_PER_EPISODE,
  TOTAL_PHOTOS,
  FIT_TITLE_PX,
  FIT_NAME_PX,
} from "./lis-data";
import {
  bookBox,
  isWide,
  pageDesk,
  paperOffset,
  spreadDesk,
} from "./lis-geometry";
import { lisWidget, useLisView, type LisView } from "./lis-widget";
import {
  Arrow,
  Art,
  Book,
  BookStand,
  Leaf,
  Fade,
  Scratch,
  Tip,
  ragged,
  spoken,
  tipProps,
  usePage,
} from "./lis-parts";

type Photos = ReturnType<typeof readPhotos>;

const SKETCH_SLOTS: [number, number, number][] = [
  [68.4, 82.9, -19.8],
  [186.9, 60.3, -5],
  [138.8, 204.8, 4.5],
  [303.9, 156.6, -7],
  [261.7, 285.9, 10],
  [415.5, 111.1, -22],
  [526, 58.4, -5],
  [646.8, 162.3, -10],
  [454, 242.1, -3],
  [564.5, 289.6, 5],
];

const SMALL_SLOTS: [number, number, number][] = [
  [49.1, 49.9, -6],
  [132.9, 54.1, 4],
  [215.5, 49, -3],
  [298.5, 54, 6],
  [74, 144, 5],
  [170, 148, -4],
  [266, 143, 3],
  [52, 238, -3],
  [148, 242, 5],
  [244, 237, -5],
];

const LONG = new Set(["51", "55"]);
const START_PILE_TURN = 3;
const PILE_PREVIEW = 3;
const INDEX_PREVIEW = 2;
const BIG_PHOTO_PX = 112;
const SMALL_PHOTO_PX = 81;
const MAX_SMALL_PHOTO_PX = 96;
const SKETCH_AREA = { w: 708, h: 348 };
const SMALL_AREA = { w: 348, h: 348 };
const MAX_FAN_PX = 132;
const FANNED_PX = 158;
const INDEX_TUCK_PX = 360;
const LONG_PHOTO_SCALE = 1.05;
const LONG_PHOTO_RATIO = 1.0875;
const PHOTO_RATIO = 1.154;

function takenSlots(data: LisData, value: Photos): string[] {
  const taken = new Set<string>();
  const unplaced: Photos["photos"] = [];
  for (const photo of value.photos) {
    const slot = data.photoIds[photo.id];
    if (slot && data.slots[slot]) taken.add(slot);
    else unplaced.push(photo);
  }
  const free = Object.keys(data.slots).sort((a, b) => a.localeCompare(b));
  for (const photo of unplaced) {
    const open = free.filter(
      (slot) => Number(slot[0]) === photo.episode && !taken.has(slot)
    );
    const slot =
      open.find((key) => photo.id.startsWith(data.slots[key])) ?? open[0];
    if (slot) taken.add(slot);
  }
  return [...taken];
}

const indexWidth = (width: number) => {
  if (width >= 880) return 290;
  return width >= 780 ? 236 : 0;
};

const inEpisode = (taken: string[], episode: number) =>
  taken.filter((slot) => Number(slot[0]) === episode);

function pileOf(taken: string[], episode: number, size: number) {
  const mine = inEpisode(taken, episode).sort((a, b) => a.localeCompare(b));
  const missing = Array.from(
    { length: PHOTOS_PER_EPISODE },
    (_, i) => `${episode}${i}`
  ).filter((slot) => !mine.includes(slot));
  return [
    ...mine.map((slot) => `${slot}u`),
    ...missing.map((slot) => `${slot}l`),
  ]
    .filter((id) => !LONG.has(id.slice(0, 2)))
    .slice(0, size)
    .reverse();
}

function Pile({ taken }: Readonly<{ taken: string[] }>) {
  const { w, t } = useLisView();
  const short = taken
    .filter((slot) => !LONG.has(slot))
    .sort((a, b) => a.localeCompare(b));
  const [turn, setTurn] = useState(START_PILE_TURN);
  const picture = (offset: number) =>
    short.length
      ? `f${short[(turn + offset) % short.length]}u`
      : `f1${offset}l`;
  return (
    <>
      <div
        className="lis-cutb lis-phb"
        style={ragged(w, 168, 14, [1.5, 1.5, 2, 1.5])}
      >
        <Art id="book_ph" />
      </div>
      <div
        className="lis-stack"
        style={
          {
            "--lis-fan": `${Math.max(0, Math.min(MAX_FAN_PX, (w - FANNED_PX) / 2))}px`,
          } as CSSProperties
        }
      >
        <span>
          <Art id={picture(2)} />
        </span>
        <span>
          <Art id={picture(1)} />
        </span>
        {short.length ? (
          <button
            type="button"
            aria-label={`${t("widget_lis_photos")}, ${t("widget_lis_next")}`}
            onClick={() => setTurn((value) => value + 1)}
          >
            <Fade id={`${turn}`}>
              <Art id={picture(0)} />
            </Fade>
            <Art id={picture(0)} className="lis-ghost" />
          </button>
        ) : (
          <span>
            <Art id={picture(0)} />
          </span>
        )}
      </div>
      <div className="lis-pn">
        <span>
          {taken.length}/{TOTAL_PHOTOS}
        </span>
      </div>
    </>
  );
}

function Strip({ taken }: Readonly<{ taken: string[] }>) {
  const { w, t, text } = useLisView();
  return (
    <>
      <Scratch kind={2} />
      <div className="lis-hd">
        <span className="lis-h" data-fit={FIT_TITLE_PX}>
          {t("widget_lis_photos")}
        </span>
        <b className="lis-wob">
          {taken.length}/{TOTAL_PHOTOS}
        </b>
      </div>
      <div
        className="lis-stk lis-rov"
        style={{ "--lis-c": `${(w - 34) / 5}px` } as CSSProperties}
      >
        {EPISODES.map((episode, at) => {
          const title = t("widget_lis_episode", { number: episode });
          const notes = [text.ept[at] ?? ""];
          return (
            <div
              key={episode}
              className="lis-host"
              {...tipProps(spoken(title, [], notes), at)}
            >
              {pileOf(taken, episode, PILE_PREVIEW).map((id) => (
                <span key={id} className="lis-pic">
                  <Art id={`f${id}`} />
                </span>
              ))}
              <b>
                {inEpisode(taken, episode).length}/{PHOTOS_PER_EPISODE}
              </b>
              <Tip title={title} notes={notes} />
            </div>
          );
        })}
      </div>
    </>
  );
}

function EpisodeIndex({
  width,
  current,
  taken,
  onGo,
}: Readonly<{
  width: number;
  current: number;
  taken: string[];
  onGo: (step: number) => void;
}>) {
  const { w, t, text } = useLisView();
  return (
    <>
      <Leaf from={w - INDEX_TUCK_PX} />
      <div
        className="lis-sd lis-ix"
        style={{ left: w - width + 10, width: width - 46 }}
      >
        <div className="lis-hx">
          <span className="lis-h" data-fit={FIT_TITLE_PX}>
            {t("widget_lis_photos")}
          </span>
          <b className="lis-wob">
            {taken.length}/{TOTAL_PHOTOS}
          </b>
        </div>
        {EPISODES.map((episode, at) => {
          const count = `${inEpisode(taken, episode).length}/${PHOTOS_PER_EPISODE}`;
          const title = text.ept[at] ?? "";
          return (
            <button
              key={episode}
              type="button"
              aria-current={episode === current || undefined}
              aria-label={`${t("widget_lis_episode", { number: episode })} ${title} ${count}`}
              onClick={() => onGo(episode - current)}
            >
              <span className="lis-pl">
                {pileOf(taken, episode, INDEX_PREVIEW).map((id) => (
                  <Art key={id} id={`f${id}`} />
                ))}
              </span>
              <span className="lis-nmx">{title}</span>
              <b>{count}</b>
            </button>
          );
        })}
      </div>
    </>
  );
}

function Collection({
  value,
  taken,
}: Readonly<{ value: Photos; taken: string[] }>) {
  const { w, t, data, text } = useLisView();
  const [index, go] = usePage(value.episode - 1, EPISODES.length);
  const episode = index + 1;
  const side = indexWidth(w);
  const room = w - side;
  const big = isWide(room);
  const desk = big ? spreadDesk(room) : pageDesk(room);
  const box = bookBox(desk);
  const area = big ? SKETCH_AREA : SMALL_AREA;
  const baseWidth = big
    ? BIG_PHOTO_PX
    : Math.min(
        MAX_SMALL_PHOTO_PX,
        SMALL_PHOTO_PX * Math.min(box.w / area.w, box.h / 330)
      );
  const baseHeight = baseWidth * PHOTO_RATIO;
  const spread = {
    x: (box.w - baseWidth) / (area.w - baseWidth),
    y: (box.h - baseHeight) / (area.h - baseHeight),
  };
  const spots = (big ? SKETCH_SLOTS : SMALL_SLOTS).map(
    ([x, y, rotate]) =>
      [
        baseWidth / 2 + (x - baseWidth / 2) * spread.x,
        baseHeight / 2 + (y - baseHeight / 2) * spread.y,
        rotate,
      ] as const
  );
  const count = inEpisode(taken, episode).length;
  return (
    <>
      {side > 0 && (
        <EpisodeIndex width={side} current={episode} taken={taken} onGo={go} />
      )}
      <BookStand desk={desk}>
        <Fade id={`${episode}`}>
          <Book
            desk={desk}
            seed={4}
            photos
            offset={paperOffset(desk, big ? undefined : 1)}
          />
          <div className="lis-rov">
            {spots.map(([x, y, rotate], i) => {
              const slot = `${episode}${i}`;
              const got = taken.includes(slot);
              const long = got && LONG.has(slot);
              const width = long
                ? Math.round(baseWidth * LONG_PHOTO_SCALE)
                : baseWidth;
              const code = data.slots[slot];
              const scene = data.scn.findIndex((row) => row[1] === code);
              const title = text.sc[scene] ?? "";
              const notes = got ? [] : [t("widget_lis_not_taken")];
              return (
                <div
                  key={slot}
                  className="lis-ph lis-host"
                  style={
                    {
                      left: x - width / 2,
                      top:
                        y -
                        (width * (long ? LONG_PHOTO_RATIO : PHOTO_RATIO)) / 2,
                      width,
                      rotate: `${rotate}deg`,
                    } as CSSProperties
                  }
                  {...tipProps(
                    spoken(
                      `${t("widget_lis_photos")} ${i + 1}, ${title}`,
                      [],
                      notes
                    ),
                    i
                  )}
                >
                  <Art id={`f${slot}${got ? "u" : "l"}`} />
                  <Tip title={title} notes={notes} />
                </div>
              );
            })}
          </div>
        </Fade>
        <div className="lis-plab">
          <Arrow step={-1} disabled={index <= 0} onGo={go} />
          <div className="lis-fr">
            <b key={`count-${episode}`} data-fit={FIT_NAME_PX}>
              {t("widget_lis_episode", { number: episode })}
              {"  "}
              {count}/{PHOTOS_PER_EPISODE}
            </b>
            {big && (
              <b key={`title-${episode}`} data-fit={FIT_NAME_PX}>
                {text.ept[index]}
              </b>
            )}
          </div>
          <Arrow step={1} disabled={index >= EPISODES.length - 1} onGo={go} />
        </div>
      </BookStand>
    </>
  );
}

function PhotosCard({
  value,
  view,
}: Readonly<{ value: Photos; view: LisView }>) {
  const taken = takenSlots(view.data, value);
  if (view.z === "1x1") return <Pile taken={taken} />;
  if (view.z === "2x1") return <Strip taken={taken} />;
  return <Collection value={value} taken={taken} />;
}

export const LisPhotosWidget = lisWidget({
  type: "g_lis_photos",
  read: readPhotos,
  render: (value, view) => <PhotosCard value={value} view={view} />,
});
