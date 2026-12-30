import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  geometryDashWidget,
  type GeometryDashView,
} from "./geometry-dash-widget";
import { PATHS, count, counts, records, textOf } from "./geometry-dash-data";
import {
  Backdrop,
  Bar,
  Button,
  Sprite,
  Stage,
  Text,
  round,
  spriteSize,
} from "./geometry-dash-parts";

const MAX_PROGRESS = 1000;
const MAX_RANK = 10;
const MAX_SHARDS = 100;
const RING_RADIUS = 112;
const RING_X = 189;
const RING_Y = 168;

interface Paths {
  active: number;
  list: { progress: number; rank: number }[];
  shards: number[];
}

function Card({
  paths,
  view,
}: Readonly<{ paths: Paths; view: GeometryDashView }>) {
  const [pick, setPick] = useState<number | null>(null);
  const { t, number } = view.text;
  const { i18n } = useTranslation();
  const spriteText = i18n.language.startsWith("en");
  const best = paths.list.reduce(
    (found, path, index) =>
      path.progress > paths.list[found].progress ? index : found,
    0
  );
  const at = pick ?? (paths.active >= 0 ? paths.active : best);
  const [key, color] = PATHS[at];
  const { progress, rank } = paths.list[at];
  const name = t(`widget_geometry_dash_path_${key}`);
  const title = spriteSize(view, "paths_sheet", "title", 30);
  const label = spriteSize(view, "paths_sheet", `label_${key}`, 22);
  const center = spriteSize(view, "paths_sheet", `icon_${key}`, 62);

  return (
    <Stage
      view={view}
      width={378}
      height={524}
      background={<Backdrop view={view} image="bg" color="rgb(0, 73, 184)" />}
    >
      <div className="gd-paths__title" style={{ top: 8 }}>
        {spriteText ? (
          <span role="img" aria-label={t("widget_geometry_dash_paths")}>
            <Sprite view={view} sheet="paths_sheet" name="title" {...title} />
          </span>
        ) : (
          <Text view={view} px={26} font="gold_font">
            {t("widget_geometry_dash_paths")}
          </Text>
        )}
      </div>
      <Sprite
        view={view}
        sheet="paths_sheet"
        name="disc"
        height={150}
        style={{ position: "absolute", left: 114, top: 93 }}
      />
      <div className="gd-paths__center">
        <span role="img" aria-label={name}>
          <Sprite
            view={view}
            sheet="paths_sheet"
            name={`icon_${key}`}
            {...center}
          />
        </span>
        <Text view={view} px={15} font="gold_font" max={130}>
          {t("widget_geometry_dash_rank", { rank })}
        </Text>
      </div>
      {PATHS.map(([path, glow], index) => {
        const angle = (index / PATHS.length) * 2 * Math.PI - Math.PI / 2;
        const own = paths.list[index];
        const active = index === paths.active;
        return (
          <Button
            key={path}
            label={t("widget_geometry_dash_path_button", {
              path: t(`widget_geometry_dash_path_${path}`),
              points: number(own.progress),
              rank: own.rank,
            })}
            pressed={index === at}
            onClick={() => setPick(index)}
            className="gd-paths__node"
            style={{
              left: round(RING_X + RING_RADIUS * Math.cos(angle) - 24),
              top: round(RING_Y + RING_RADIUS * Math.sin(angle) - 28),
              opacity: active || own.progress > 0 ? 1 : 0.6,
              scale: index === at ? "1.12" : "1",
            }}
          >
            <Sprite
              view={view}
              sheet="paths_sheet"
              name={`icon_${path}`}
              height={36}
              style={{
                filter: active
                  ? `drop-shadow(0 0 3px #fff) drop-shadow(0 0 6px ${glow})`
                  : undefined,
              }}
            />
            <Text view={view} px={10}>
              {number(own.progress)}
            </Text>
          </Button>
        );
      })}
      <div className="gd-paths__panel">
        <Sprite
          view={view}
          sheet="paths_sheet"
          name="panel"
          width={340}
          height={112}
          style={{ position: "absolute", left: 0, top: 0 }}
        />
        <div className="gd-paths__name">
          {spriteText ? (
            <span role="img" aria-label={name}>
              <Sprite
                view={view}
                sheet="paths_sheet"
                name={`label_${key}`}
                {...label}
              />
            </span>
          ) : (
            <Text view={view} px={20} font="gold_font" max={300}>
              {name}
            </Text>
          )}
        </div>
        <div className="gd-paths__bar">
          <Bar
            view={view}
            width={290}
            fraction={progress / MAX_PROGRESS}
            color={color}
            text={`${number(Math.min(progress, MAX_PROGRESS))}/${MAX_PROGRESS}`}
            px={12}
            label={name}
          >
            {Array.from({ length: MAX_RANK - 1 }, (_, index) => (
              <span
                key={index}
                className="gd-paths__tick"
                style={{ left: round(2 + (286 * (index + 1)) / MAX_RANK) }}
              />
            ))}
          </Bar>
        </div>
        <div className="gd-paths__foot">
          <Text view={view} px={13}>
            {t("widget_geometry_dash_rank_of", { rank, all: MAX_RANK })}
          </Text>
          <Text
            view={view}
            px={13}
            font={at === paths.active ? "gold_font" : "big_font"}
          >
            {t(
              at === paths.active
                ? "widget_geometry_dash_active"
                : "widget_geometry_dash_inactive"
            )}
          </Text>
        </div>
      </div>
      <div className="gd-paths__shards">
        {PATHS.map(([path], index) => (
          <div
            key={path}
            role="img"
            aria-label={t("widget_geometry_dash_shards", {
              path: t(`widget_geometry_dash_path_${path}`),
              value: paths.shards[index],
              all: MAX_SHARDS,
            })}
            style={{ opacity: paths.shards[index] ? 1 : 0.5 }}
          >
            <Sprite
              view={view}
              sheet="paths_sheet"
              name={`shard_${path}`}
              height={26}
            />
            <Text view={view} px={14}>
              {String(paths.shards[index])}
            </Text>
          </div>
        ))}
      </div>
    </Stage>
  );
}

export const GeometryDashPathsWidget = geometryDashWidget<Paths>({
  type: "g_gd_paths",
  needsNames: true,
  hasControls: true,
  read: (data) => {
    const list = records(data.paths);
    return {
      active: PATHS.findIndex(([path]) => path === textOf(data.active)),
      list: PATHS.map((_, index) => ({
        progress: count(list[index]?.progress),
        rank: Math.min(count(list[index]?.rank), MAX_RANK),
      })),
      shards: counts(data.shards, PATHS.length),
    };
  },
  summary: (paths, { t, number }) =>
    t("widget_geometry_dash_paths_summary", {
      points: number(paths.list.reduce((sum, path) => sum + path.progress, 0)),
      shards: number(paths.shards.reduce((sum, value) => sum + value, 0)),
    }),
  render: (paths, view) => <Card paths={paths} view={view} />,
});
