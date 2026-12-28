import { clock, count, orNull } from "./dave-data";
import { fitGrid } from "./dave-layout";
import { delay, Picture } from "../slot-game/stats-parts";
import { Backdrop, Label, Line, PixelIcon } from "./dave-parts";
import { daveWidget } from "./dave-widget";

const SHOAL_ENTRY_SECONDS = 1.5;
const DEPTH_SCALES = [50, 100, 200, 300, 400, 500, 600, 800, 1000];
const DEPTH_STEP = 500;
const SURFACE_PX = 20;
const BOTTOM_PX = 372;
const RULER_PX = 70;
const MAX_SHOAL = 160;
const SHOAL_TOP_PX = 148;

export const DaveLogWidget = daveWidget({
  type: "g_dave_log",
  read: (data) => {
    const dives = count(data.totalDives);
    return dives
      ? {
          dives,
          deepest: orNull(Math.floor(count(data.deepestDiveMetres))),
          longest: orNull(count(data.bestDiveTimeSeconds)),
          fish: orNull(count(data.mostFishInOneDive)),
          items: orNull(count(data.mostItemsInOneDive)),
        }
      : null;
  },
  summary: (log, { t, number }) =>
    [
      t("widget_dave_log_summary", { dives: number(log.dives) }),
      log.deepest &&
        t("widget_dave_depth_summary", { depth: number(log.deepest) }),
      log.longest &&
        t("widget_dave_longest_summary", { time: clock(log.longest) }),
      log.fish && t("widget_dave_haul_summary", { fish: number(log.fish) }),
      log.items && t("widget_dave_items_summary", { items: number(log.items) }),
    ]
      .filter(Boolean)
      .join(" "),
  render: (log, view) => {
    const { t, number } = view.text;
    const width = view.box.w - 56;
    const rows: [label: string, value: string | null][] = [
      [
        t("widget_dave_deepest"),
        log.deepest ? `${number(log.deepest)}m` : null,
      ],
      [t("widget_dave_longest"), log.longest ? clock(log.longest) : null],
      [t("widget_dave_most_fish"), log.fish ? number(log.fish) : null],
      [t("widget_dave_most_items"), log.items ? number(log.items) : null],
    ];
    return (
      <>
        <Backdrop view={view} id="ui/log" className="dave-log__board" />
        <div className="dave-log">
          <Label width={width} size={24}>
            {t("widget_dave_dives")}
          </Label>
          <Line width={width - 40} size={120} className="dave-log__dives">
            {number(log.dives)}
          </Line>
          {rows.map(([label, value]) => (
            <div key={label} className="dave-log__row">
              <Line width={width * 0.44} size={30}>
                {label}
              </Line>
              <Line width={width * 0.44} size={68} className="dave-log__best">
                {value ?? "-"}
              </Line>
            </div>
          ))}
        </div>
      </>
    );
  },
});

export const DaveDepthWidget = daveWidget({
  type: "g_dave_depth",
  read: (data) => orNull(Math.floor(count(data.deepestDiveMetres))),
  summary: (depth, { t, number }) =>
    t("widget_dave_depth_summary", { depth: number(depth) }),
  render: (depth, view) => {
    const { t, number } = view.text;
    const scale =
      DEPTH_SCALES.find((step) => step >= depth) ??
      Math.ceil(depth / DEPTH_STEP) * DEPTH_STEP;
    const at = (metres: number) =>
      SURFACE_PX + ((BOTTOM_PX - SURFACE_PX) * metres) / scale;
    return (
      <>
        <div className="dave-depth__water">
          {["a", "b", "c"].map((zone) => (
            <Picture
              key={zone}
              view={view}
              id={`ui/depth-${zone}`}
              className="dave-pixels"
            />
          ))}
        </div>
        {Array.from({ length: 6 }, (_, index) => (
          <Picture
            key={index}
            view={view}
            id="ui/ruler"
            className="dave-depth__ruler"
            style={{ top: 8 + RULER_PX * index }}
          />
        ))}
        {[0, scale / 2, scale].map((metres) => (
          <span
            key={metres}
            className="dave-line dave-depth__tick"
            style={{ top: at(metres) }}
          >
            {number(metres)}m
          </span>
        ))}
        <div className="dave-depth__dave" style={{ top: at(depth) }}>
          <PixelIcon view={view} id="ui/dave" width={90} height={100} />
          <Picture view={view} id="ui/best-mark" />
        </div>
        <div className="dave-depth__record">
          <Line width={view.box.w - 24} size={72} className="dave-hero">
            {`${number(depth)}m`}
          </Line>
          <Label width={view.box.w - 24} size={22}>
            {t("widget_dave_deepest_dive")}
          </Label>
        </div>
      </>
    );
  },
});

export const DaveLongestWidget = daveWidget({
  type: "g_dave_longest",
  read: (data) => orNull(count(data.bestDiveTimeSeconds)),
  summary: (seconds, { t }) =>
    t("widget_dave_longest_summary", { time: clock(seconds) }),
  render: (seconds, view) => {
    const angle = (seconds % 3600) / 10;
    const pointsUp = angle < 90 || angle > 270;
    return (
      <div className="dave-longest">
        <div className="dave-longest__watch">
          <Picture view={view} id="ui/watch" />
          <Label
            width={104}
            size={22}
            className={pointsUp ? "dave-longest__best--low" : undefined}
          >
            {view.text.t("widget_dave_best")}
          </Label>
          <Picture
            view={view}
            id="ui/watch-hand"
            className="dave-longest__hand"
            style={{ rotate: `${angle}deg` }}
          />
        </div>
        <Line width={view.box.w - 30} size={74}>
          {clock(seconds)}
        </Line>
        <Label
          width={view.box.w - 24}
          size={22}
          className="dave-longest__label"
        >
          {view.text.t("widget_dave_longest_dive")}
        </Label>
      </div>
    );
  },
});

export const DaveHaulWidget = daveWidget({
  type: "g_dave_haul",
  read: (data) => orNull(count(data.mostFishInOneDive)),
  summary: (fish, { t, number }) =>
    t("widget_dave_haul_summary", { fish: number(fish) }),
  render: (fish, view) => {
    const { box, art, text } = view;
    const mark = art.item("ui/fish-mark");
    const shown = Math.min(fish, MAX_SHOAL);
    const cell = { w: mark?.w ?? 1, h: mark?.h ?? 1 };
    const { columns, scale } = fitGrid(
      shown,
      cell,
      { x: 8, y: 8 },
      {
        w: box.w - 48,
        h: box.h - SHOAL_TOP_PX - 16,
      }
    );
    const figure = view.text.number(fish);
    const figureWidth = Math.min(box.w * 0.34, 62 * figure.length + 12);
    return (
      <>
        {art.item("ui/aquarium-960w") && (
          <img
            className="dave-backdrop"
            srcSet={["640", "960"]
              .map((width) => `${art.src(`ui/aquarium-${width}w`)} ${width}w`)
              .join(", ")}
            sizes={`${Math.ceil(Math.max(box.w, (box.h * 16) / 9) * view.scale)}px`}
            src={art.src("ui/aquarium-960w")}
            alt=""
            draggable={false}
          />
        )}
        <div className="dave-haul__head">
          <Line width={figureWidth} size={124} className="dave-hero">
            {figure}
          </Line>
          <div>
            <Label
              width={box.w - figureWidth - 72}
              size={box.w < 500 ? 24 : 32}
              wraps={!view.isWide}
              className="dave-haul__label"
            >
              {text.t("widget_dave_fish_in_one_dive", { count: fish })}
            </Label>
            <Line width={box.w - figureWidth - 72} size={22}>
              {text.t("widget_dave_personal_best")}
            </Line>
          </div>
        </div>
        <div
          className="dave-haul__shoal"
          style={{
            top: SHOAL_TOP_PX,
            gridTemplateColumns: `repeat(${columns}, ${cell.w * scale}px)`,
          }}
        >
          {Array.from({ length: shown }, (_, index) => (
            <Picture
              key={index}
              view={view}
              id={index === shown - 1 ? "ui/fish-mark-gold" : "ui/fish-mark"}
              style={{
                width: cell.w * scale,
                height: cell.h * scale,
                ...delay((index * SHOAL_ENTRY_SECONDS) / shown),
              }}
            />
          ))}
        </div>
      </>
    );
  },
});

export const DaveAliveWidget = daveWidget({
  type: "g_dave_alive",
  read: (data) => {
    const dives = count(data.totalDives);
    return dives ? { dives, neverDied: data.hasEverDied === false } : null;
  },
  summary: ({ dives, neverDied }, { t, number }) =>
    t(
      neverDied
        ? "widget_dave_alive_summary_never"
        : "widget_dave_alive_summary_dives",
      { dives: number(dives) }
    ),
  render: ({ dives, neverDied }, view) => {
    const { t, number } = view.text;
    const total = t("widget_dave_dive_count", {
      count: dives,
      value: number(dives),
    });
    return (
      <div className="dave-alive">
        <PixelIcon
          view={view}
          id="ui/dave"
          width={100}
          height={140}
          maxScale={3}
        />
        <div>
          {neverDied ? (
            <>
              <Label width={146} size={44}>
                {t("widget_dave_never_died_1")}
              </Label>
              <Label width={146} size={44}>
                {t("widget_dave_never_died_2")}
              </Label>
              <Line width={146} size={22}>
                {total}
              </Line>
            </>
          ) : (
            <>
              <Line width={146} size={66}>
                {number(dives)}
              </Line>
              <Label width={146} size={26}>
                {t("widget_dave_dives")}
              </Label>
            </>
          )}
        </div>
      </div>
    );
  },
});

const ARCADE = [
  { key: "leahsRunBestScore", art: "ui/arcade-leah", name: "Leahs RUN!" },
  { key: "spaceBestScore", art: "ui/arcade-space", name: "Space Diver" },
  { key: "flappyBirdBestScore", art: "ui/arcade-flappy", name: "Bouncy Dumbo" },
  {
    key: "beatEmUpBestScore",
    art: "ui/arcade-beatemup",
    name: "Sea Blue’s Hideout",
  },
] as const;

export const DaveArcadeWidget = daveWidget({
  type: "g_dave_arcade",
  read: (data) => {
    const played = ARCADE.map((game) => ({
      ...game,
      score: count(data[game.key]),
    })).filter((game) => game.score > 0);
    return played.length ? played : null;
  },
  summary: (played, { t, number }) =>
    t("widget_dave_arcade_summary", {
      scores: played
        .map((game) => `${game.name} ${number(game.score)}`)
        .join(", "),
    }),
  render: (played, view) =>
    played.map((game) => (
      <div key={game.key} className="dave-arcade__game">
        <Backdrop view={view} id={game.art} />
        <Line width={view.box.w * 0.6} size={46} className="dave-hero">
          {view.text.number(game.score)}
        </Line>
        <Line width={view.box.w * 0.6} size={20}>
          {game.name}
        </Line>
      </div>
    )),
});
