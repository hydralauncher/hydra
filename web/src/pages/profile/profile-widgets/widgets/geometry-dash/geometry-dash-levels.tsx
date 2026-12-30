import { useState } from "react";
import {
  geometryDashWidget,
  type GeometryDashView,
} from "./geometry-dash-widget";
import { count, records } from "./geometry-dash-data";
import {
  Backdrop,
  Bar,
  Button,
  Sprite,
  Stage,
  arrowKeys,
  Text,
  spriteSize,
} from "./geometry-dash-parts";

const COINS_PER_LEVEL = 3;
const ORBS_PER_STAR = 25;
const DOT_PX = 9;
const PAGE_COLORS = [
  [0, 0, 255],
  [255, 0, 255],
  [255, 0, 125],
  [255, 0, 0],
  [255, 125, 0],
  [255, 255, 0],
  [0, 255, 0],
  [0, 255, 255],
  [0, 125, 255],
];
const DIFFICULTIES = [
  "unrated",
  "easy",
  "normal",
  "hard",
  "harder",
  "insane",
  "demon",
];

interface MainLevel {
  id: number;
  name: string;
  difficulty: number;
  stars: number;
  normal: number;
  practice: number;
  coins: number;
  completed: boolean;
  orbs: number;
  orbsMax: number;
}

const rgb = (color: number[], factor: number) =>
  `rgb(${color.map((value) => Math.round(value * factor)).join(",")})`;

function Card({
  levels,
  view,
}: Readonly<{ levels: MainLevel[]; view: GeometryDashView }>) {
  const [page, setPage] = useState<number | null>(null);
  const { t, number } = view.text;
  const open = levels.findIndex((level) => !level.completed);
  const at = page ?? (open < 0 ? levels.length - 1 : open);
  const level = levels[at];
  const color = PAGE_COLORS[at % PAGE_COLORS.length];
  const turn = (step: number) =>
    setPage((at + step + levels.length) % levels.length);
  const arrow = spriteSize(view, "atlas", "arrow", 34);
  const bars = [
    ["normal", level.normal, "#00ff00", 116],
    ["practice", level.practice, "#00ffff", 168],
  ] as const;

  return (
    <div className="gd-keys" onKeyDown={arrowKeys(turn)}>
      <Stage
        view={view}
        width={378}
        height={300}
        anchor="bottom"
        background={
          <>
            <Backdrop view={view} image="gradient" color={rgb(color, 1)} />
            <div
              className="gd-ground"
              style={{
                backgroundColor: rgb(color, 0.75),
                backgroundImage: `url(${view.art.src("groundw")})`,
              }}
            />
          </>
        }
      >
        <Sprite
          view={view}
          name="floor"
          width={330}
          height={3}
          style={{ position: "absolute", left: 24, top: 241 }}
        />
        <div className="gd-level">
          <div
            className="gd-level__stars"
            role="img"
            aria-label={t("widget_geometry_dash_stars", { count: level.stars })}
          >
            <Text view={view} px={15}>
              {number(level.stars)}
            </Text>
            <Sprite view={view} name="star" height={17} />
          </div>
          <span
            className="gd-level__face"
            role="img"
            aria-label={t(
              `widget_geometry_dash_${DIFFICULTIES[level.difficulty] ?? "unrated"}`
            )}
          >
            <Sprite view={view} name={`face${level.difficulty}`} height={34} />
          </span>
          <div className="gd-level__name">
            <Text view={view} px={25} max={214}>
              {level.name}
            </Text>
          </div>
          <div className="gd-level__orbs">
            <Text view={view} px={12}>
              {`${level.orbs}/${level.orbsMax}`}
            </Text>
            <Sprite view={view} name="orb" height={15} />
          </div>
          <div
            className="gd-level__coins"
            role="img"
            aria-label={t("widget_geometry_dash_coins_of", {
              value: level.coins,
              all: COINS_PER_LEVEL,
            })}
          >
            {Array.from({ length: COINS_PER_LEVEL }, (_, index) => (
              <Sprite
                key={index}
                view={view}
                name={index < level.coins ? "coin" : "coinOff"}
                height={21}
              />
            ))}
          </div>
        </div>
        {bars.map(([mode, value, fill, top]) => (
          <div key={mode} className="gd-mode" style={{ top }}>
            <Text view={view} px={14}>
              {t(`widget_geometry_dash_${mode}_mode`)}
            </Text>
            <Bar
              view={view}
              width={302}
              fraction={value / 100}
              color={fill}
              text={`${value}%`}
              px={13}
              label={t(`widget_geometry_dash_${mode}_mode`)}
            />
          </div>
        ))}
        <div className="gd-dots" style={{ top: 260 }} aria-hidden="true">
          {levels.map((dot, index) => (
            <Sprite
              key={dot.id}
              view={view}
              name={index === at ? "dotOn" : "dotOff"}
              height={DOT_PX}
            />
          ))}
        </div>
      </Stage>
      <Button
        label={t("widget_geometry_dash_previous_level")}
        onClick={() => turn(-1)}
        className="gd-level-arrow gd-level-arrow--previous"
        style={{ ...arrow }}
      >
        <Sprite view={view} name="arrow" height={34} />
      </Button>
      <Button
        label={t("widget_geometry_dash_next_level")}
        onClick={() => turn(1)}
        className="gd-level-arrow gd-level-arrow--next"
        style={{ ...arrow }}
      >
        <Sprite view={view} name="arrow" height={34} />
      </Button>
    </div>
  );
}

export const GeometryDashMainLevelsWidget = geometryDashWidget<MainLevel[]>({
  type: "g_gd_main_levels",
  hasControls: true,
  needsNames: true,
  read: (data, names) => {
    const saved = new Map(
      records(data.levels).map((level) => [level.id, level])
    );
    return names.mainLevels.map((level) => {
      const own = saved.get(level.id) ?? {};
      const orbsMax = ORBS_PER_STAR * (level.stars + 1);
      return {
        ...level,
        normal: count(own.normal),
        practice: count(own.practice),
        coins: Math.min(count(own.coins), COINS_PER_LEVEL),
        completed: own.completed === true,
        orbs: Math.floor((orbsMax * count(own.orbPercent)) / 100),
        orbsMax,
      };
    });
  },
  summary: (levels, { t, number }) =>
    t("widget_geometry_dash_main_levels_summary", {
      done: levels.filter((level) => level.completed).length,
      all: levels.length,
      coins: levels.reduce((sum, level) => sum + level.coins, 0),
      stars: number(
        levels.reduce(
          (sum, level) => sum + (level.completed ? level.stars : 0),
          0
        )
      ),
    }),
  render: (levels, view) => <Card levels={levels} view={view} />,
});
