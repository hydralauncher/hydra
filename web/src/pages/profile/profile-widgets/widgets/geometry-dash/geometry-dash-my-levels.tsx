import { useState } from "react";
import {
  geometryDashWidget,
  type GeometryDashView,
} from "./geometry-dash-widget";
import { count, records, textOf } from "./geometry-dash-data";
import {
  Backdrop,
  Button,
  Sprite,
  Stage,
  Text,
  spriteSize,
} from "./geometry-dash-parts";

const PER_PAGE = 4;
const HIGH_OBJECTS = 40000;
const LENGTHS = new Set([
  "tiny",
  "short",
  "medium",
  "long",
  "xl",
  "platformer",
]);

interface Level {
  name: string;
  length: string;
  objects: number | null;
  verified: boolean;
  uploaded: boolean;
  customSong: number;
  officialSong: number;
  attempts: number;
  jumps: number;
  normal: number;
  practice: number;
  editorSeconds: number;
  copiesSeconds: number;
  verificationSeconds: number | null;
  coins: number;
}

interface MyLevels {
  count: number;
  verified: number;
  objects: number;
  editorSeconds: number;
  levels: Level[];
}

const optional = (value: unknown) => (typeof value === "number" ? value : null);

const statusOf = (level: Level) => {
  if (level.uploaded) return ["uploaded", "upload"] as const;
  return level.verified
    ? (["verified", "checkOn"] as const)
    : (["unverified", "checkOff"] as const);
};

function songOf(level: Level, view: GeometryDashView) {
  if (level.customSong) {
    return view.text.t("widget_geometry_dash_song_id", {
      id: level.customSong,
    });
  }
  return (
    view.names.mainLevels[level.officialSong]?.name ??
    view.text.t("widget_geometry_dash_official_song", {
      id: level.officialSong + 1,
    })
  );
}

function duration(seconds: number, number: (value: number) => string) {
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  if (hours) return `${number(hours)}h ${minutes}m`;
  if (minutes) return `${minutes}m ${seconds % 60}s`;
  return `${seconds % 60}s`;
}

function Info({
  level,
  view,
  onClose,
}: Readonly<{ level: Level; view: GeometryDashView; onClose: () => void }>) {
  const { t, number } = view.text;
  const lines: [string, string][] = [
    ["length", t(`widget_geometry_dash_length_${level.length}`)],
    [
      "objects",
      level.objects === null
        ? t("widget_geometry_dash_unknown")
        : number(level.objects),
    ],
    ["song", songOf(level, view)],
    ["attempts", number(level.attempts)],
    ["jumps", number(level.jumps)],
    ["normal", `${level.normal}%`],
    ["practice", `${level.practice}%`],
    ["editor_time", duration(level.editorSeconds, number)],
  ];
  if (level.copiesSeconds) {
    lines.push(["from_copies", duration(level.copiesSeconds, number)]);
  }
  if (level.verificationSeconds !== null) {
    lines.push(["verified_in", duration(level.verificationSeconds, number)]);
  }
  if (level.coins) lines.push(["user_coins", String(level.coins)]);
  lines.push(["status", t(`widget_geometry_dash_${statusOf(level)[0]}`)]);

  return (
    <div
      className="gd-info"
      role="dialog"
      aria-label={level.name}
      style={{
        borderImage: `url(${view.art.src("square01")}) 44 fill / 22px stretch`,
      }}
    >
      <div className="gd-info__name">
        <Text view={view} px={18} max={250}>
          {level.name}
        </Text>
      </div>
      <div className="gd-info__lines">
        {lines.map(([key, value]) => (
          <div key={key}>
            <Text view={view} px={11} font="gold_font">
              {t(`widget_geometry_dash_${key}`)}
            </Text>
            <Text view={view} px={10} max={170}>
              {value}
            </Text>
          </div>
        ))}
      </div>
      <Button
        label={t("widget_geometry_dash_close")}
        onClick={onClose}
        className="gd-info__close"
      >
        <Sprite view={view} sheet="created_sheet" name="close" height={36} />
      </Button>
    </div>
  );
}

function Card({
  mine,
  view,
}: Readonly<{ mine: MyLevels; view: GeometryDashView }>) {
  const { t, number } = view.text;
  const [page, setPage] = useState(0);
  const [info, setInfo] = useState<number | null>(null);
  const [x, y, width, height] = view.names.createdFrame.list;
  const frameHeight = view.names.createdFrame.height;
  const rowHeight = height / PER_PAGE;
  const pages = Math.max(1, Math.ceil(mine.levels.length / PER_PAGE));
  const at = Math.min(page, pages - 1);
  const shown = mine.levels.slice(at * PER_PAGE, (at + 1) * PER_PAGE);
  const open = info === null ? undefined : mine.levels[info];
  const turn = (step: number) => {
    setPage((at + step + pages) % pages);
    setInfo(null);
  };
  const arrow = spriteSize(view, "atlas", "arrow", 34);
  const arrowTop = Math.round(y + height / 2 - 17);
  const first = at * PER_PAGE + 1;

  return (
    <Stage
      view={view}
      width={378}
      height={Math.round(frameHeight + 6)}
      onArrow={pages > 1 && !open ? turn : undefined}
      onEscape={() => setInfo(null)}
      background={<Backdrop view={view} image="bg" color="rgb(0, 73, 184)" />}
    >
      <div className="gd-mine__list" style={{ left: x, top: y, width, height }}>
        {shown.map((level, index) => {
          const [status, icon] = statusOf(level);
          const position = at * PER_PAGE + index;
          return (
            <div
              key={position}
              className="gd-mine__row"
              style={{ height: rowHeight }}
            >
              <div style={{ top: 7 }}>
                <Text view={view} px={15} max={176}>
                  {level.name}
                </Text>
              </div>
              <div style={{ top: 27 }}>
                <span role="img" aria-label={t("widget_geometry_dash_length")}>
                  <Sprite
                    view={view}
                    sheet="created_sheet"
                    name="time"
                    height={11}
                  />
                </span>
                <Text view={view} px={9}>
                  {t(`widget_geometry_dash_length_${level.length}`)}
                </Text>
                {level.objects !== null && (
                  <>
                    <span style={{ width: 6 }} />
                    {level.objects > HIGH_OBJECTS && (
                      <Sprite
                        view={view}
                        sheet="created_sheet"
                        name="high"
                        height={10}
                      />
                    )}
                    <Text view={view} px={9}>
                      {t("widget_geometry_dash_object_count", {
                        count: level.objects,
                        value: number(level.objects),
                      })}
                    </Text>
                  </>
                )}
              </div>
              <div style={{ top: 41 }}>
                <span role="img" aria-label={t("widget_geometry_dash_song")}>
                  <Sprite
                    view={view}
                    sheet="created_sheet"
                    name="song"
                    height={10}
                  />
                </span>
                <Text view={view} px={9} max={170}>
                  {songOf(level, view)}
                </Text>
              </div>
              <Button
                label={t("widget_geometry_dash_view_level", {
                  name: level.name,
                })}
                onClick={() => setInfo(position)}
                className="gd-mine__view"
                style={{
                  borderImage: `url(${view.art.src("created_btn01")}) 20 fill / 8px stretch`,
                }}
              >
                <Text view={view} px={12} max={46}>
                  {t("widget_geometry_dash_view")}
                </Text>
              </Button>
              <div className="gd-mine__status">
                <Sprite
                  view={view}
                  sheet="created_sheet"
                  name={icon}
                  height={10}
                />
                <Text view={view} px={9} font="gold_font" max={48}>
                  {t(`widget_geometry_dash_${status}`)}
                </Text>
              </div>
            </div>
          );
        })}
        {!mine.levels.length && (
          <div className="gd-mine__empty">
            <Sprite
              view={view}
              sheet="created_sheet"
              name="newBtn"
              height={54}
              style={{ opacity: 0.9 }}
            />
            <Text view={view} px={17} max={250}>
              {t("widget_geometry_dash_no_levels")}
            </Text>
            <Text view={view} px={11} font="gold_font" max={250}>
              {t("widget_geometry_dash_no_levels_hint")}
            </Text>
          </div>
        )}
      </div>
      <div
        className="gd-mine__frame"
        style={{
          height: frameHeight,
          backgroundImage: `url(${view.art.src("created_frame")})`,
        }}
      />
      <div className="gd-center" style={{ top: 37 }}>
        <Text view={view} px={17} max={260}>
          {t("widget_geometry_dash_my_levels")}
        </Text>
      </div>
      {pages > 1 && (
        <>
          <div className="gd-mine__page">
            <Text view={view} px={11} font="gold_font">
              {t("widget_geometry_dash_page_range", {
                first,
                last: first + shown.length - 1,
                all: mine.levels.length,
              })}
            </Text>
          </div>
          <Button
            label={t("widget_geometry_dash_previous_page")}
            onClick={() => turn(-1)}
            className="gd-mine__arrow gd-flip"
            style={{ left: 6, top: arrowTop, ...arrow }}
          >
            <Sprite view={view} name="arrow" height={34} />
          </Button>
          <Button
            label={t("widget_geometry_dash_next_page")}
            onClick={() => turn(1)}
            className="gd-mine__arrow"
            style={{ right: 6, top: arrowTop, ...arrow }}
          >
            <Sprite view={view} name="arrow" height={34} />
          </Button>
        </>
      )}
      {open && <Info level={open} view={view} onClose={() => setInfo(null)} />}
    </Stage>
  );
}

export const GeometryDashMyLevelsWidget = geometryDashWidget<MyLevels>({
  type: "g_gd_my_levels",
  needsNames: true,
  hasControls: true,
  read: (data) => ({
    count: count(data.count),
    verified: count(data.verified),
    objects: count(data.objects),
    editorSeconds: count(data.editorSeconds),
    levels: records(data.levels).map((level) => {
      const length = textOf(level.length);
      return {
        name: textOf(level.name),
        length: LENGTHS.has(length) ? length : "tiny",
        objects: optional(level.objects),
        verified: level.verified === true,
        uploaded: level.uploaded === true,
        customSong: count(level.customSong),
        officialSong: count(level.officialSong),
        attempts: count(level.attempts),
        jumps: count(level.jumps),
        normal: count(level.normal),
        practice: count(level.practice),
        editorSeconds: count(level.editorSeconds),
        copiesSeconds: count(level.copiesSeconds),
        verificationSeconds: optional(level.verificationSeconds),
        coins: count(level.coins),
      };
    }),
  }),
  summary: (mine, { t, number }) =>
    t("widget_geometry_dash_my_levels_summary", {
      levels: number(mine.count),
      verified: number(mine.verified),
      objects: number(mine.objects),
      time: duration(mine.editorSeconds, number),
    }),
  render: (mine, view) => <Card mine={mine} view={view} />,
});
