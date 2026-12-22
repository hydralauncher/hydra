import {
  useState,
  type CSSProperties,
  type FocusEvent,
  type MouseEvent,
  type ReactNode,
} from "react";
import cn from "classnames";
import type { WidgetProps } from "../widget-props";
import { HollowKnightWidget, hkArt, type HkView } from "./hollow-knight-widget";
import { readHkMap } from "./hollow-knight-data";
import {
  HK_MAP_AREAS,
  HK_MAP_GRID,
  HK_MAP_GRID_RES,
  HK_MAP_HEIGHT,
  HK_MAP_WIDTH,
} from "./hollow-knight-map-geometry";
import type { HkMap } from "./hollow-knight-types";
import "./hk-map.scss";

const DUST_COUNT = 8;
const MAP_TOTAL = 14;
const MIN_NAME_SIZE = 12;
const SIDE_MARGIN = 24;
const FRAME = { top: 16, bottom: 38 };
const SMALL_FRAME = { top: 12, bottom: 58 };
const FIRST_CELL = "a".charCodeAt(0);
const NEAR_CELLS = [
  [0, 0],
  [1, 0],
  [-1, 0],
  [0, 1],
  [0, -1],
] as const;

const SIZES = {
  full: [1152, 536],
  mid: [860, 536],
  small: [568, 352],
  count: [276, 168],
} as const;

type Variant = keyof typeof SIZES;

const variantOf = (value: string): Variant =>
  Object.hasOwn(SIZES, value) ? (value as Variant) : "full";

const ZONE_AREA: Readonly<Record<string, string>> = {
  town: "dirtmouth",
  kings_pass: "dirtmouth",
  cliffs: "howling_cliffs",
  joni_grave: "howling_cliffs",
  crossroads: "forgotten_crossroads",
  shaman_temple: "forgotten_crossroads",
  final_boss: "forgotten_crossroads",
  green_path: "greenpath",
  acid_lake: "greenpath",
  noeyes_temple: "greenpath",
  royal_gardens: "queens_gardens",
  fog_canyon: "fog_canyon",
  monomon_archive: "fog_canyon",
  wastes: "fungal_wastes",
  queens_station: "fungal_wastes",
  mantis_village: "fungal_wastes",
  deepnest: "deepnest",
  ruined_tramway: "deepnest",
  distant_village: "deepnest",
  beasts_den: "deepnest",
  weavers_den: "deepnest",
  hive: "the_hive",
  outskirts: "kingdoms_edge",
  colosseum: "kingdoms_edge",
  palace_grounds: "ancient_basin",
  abyss: "ancient_basin",
  abyss_deep: "ancient_basin",
  tram_lower: "ancient_basin",
  white_palace: "ancient_basin",
  mines: "crystal_peak",
  peak: "crystal_peak",
  crystal_mound: "crystal_peak",
  resting_grounds: "resting_grounds",
  glade: "resting_grounds",
  blue_lake: "resting_grounds",
  tram_upper: "resting_grounds",
  city: "city_of_tears",
  royal_quarter: "city_of_tears",
  kings_station: "city_of_tears",
  mage_tower: "city_of_tears",
  soul_society: "city_of_tears",
  luriens_tower: "city_of_tears",
  love_tower: "city_of_tears",
  waterways: "royal_waterways",
  ismas_grove: "royal_waterways",
  godseeker_waste: "royal_waterways",
  gods_glory: "royal_waterways",
};

const shownAreas = (map: HkMap) => {
  const owned = new Set(map.areaMaps);
  return HK_MAP_AREAS.filter((area) => {
    if (area.id === "dirtmouth") return true;
    if (area.id === "the_hive") {
      return (
        owned.has("kingdoms_edge") && map.areasVisited.includes("the_hive")
      );
    }
    return owned.has(area.id);
  });
};

const areaAt = (x: number, y: number) => {
  const cell = HK_MAP_GRID[y]?.[x];
  if (!cell || cell === ".") return null;
  return HK_MAP_AREAS[cell.charCodeAt(0) - FIRST_CELL]?.id ?? null;
};

const areaUnder = (event: MouseEvent<HTMLDivElement>) => {
  const box = event.currentTarget.getBoundingClientRect();
  const x = Math.floor(
    ((event.clientX - box.left) / box.width) * HK_MAP_WIDTH * HK_MAP_GRID_RES
  );
  const y = Math.floor(
    ((event.clientY - box.top) / box.height) * HK_MAP_HEIGHT * HK_MAP_GRID_RES
  );
  for (const [dx, dy] of NEAR_CELLS) {
    const found = areaAt(x + dx, y + dy);
    if (found) return found;
  }
  return null;
};

const px = (value: number) => `calc(var(--u) * ${value.toFixed(2)})`;

function Card({
  variant,
  cls,
  label,
  role = "group",
  children,
}: Readonly<{
  variant: Variant;
  cls?: string;
  label: string;
  role?: string;
  children: ReactNode;
}>) {
  const [width, height] = SIZES[variant];
  return (
    <section
      className={`hk v-card v-map-${variant}`}
      role={role}
      aria-label={label}
    >
      <div
        className={cn("screen vs wm-screen", cls, {
          "is-small": variant === "small",
        })}
        style={
          {
            "--u": `calc(100cqw / ${width})`,
            aspectRatio: `${width} / ${height}`,
          } as CSSProperties
        }
      >
        <div className="haze" aria-hidden="true" />
        <div className="dust" aria-hidden="true">
          {Array.from({ length: DUST_COUNT }, (_, i) => (
            <i key={i} />
          ))}
        </div>
        {children}
      </div>
    </section>
  );
}

function Count({
  view,
  map,
  label,
}: Readonly<{ view: HkView; map: HkMap; label: string }>) {
  const { art, text } = view;
  const icon = map.hasMap ? "game/ui/area-map" : "game/ui/no-map";
  return (
    <Card variant="count" cls="wm-count" label={label} role="img">
      <img className="wm-ic" src={hkArt(art, icon)} alt="" draggable={false} />
      <div className="wm-body">
        {map.hasMap ? (
          <>
            <h2>{text.ui("Maps")}</h2>
            <p className="wm-num">
              {map.areaMaps.length}
              <small> / {MAP_TOTAL}</small>
            </p>
            <p className="wm-pct">
              {text.ui("Map charted")} {map.mappedPercent}%
            </p>
          </>
        ) : (
          <>
            <h2>{text.extra("PANE_MAP")}</h2>
            <p className="wm-pct">{text.ui("No map yet.")}</p>
          </>
        )}
      </div>
    </Card>
  );
}

function Frame({ view }: Readonly<{ view: HkView }>) {
  const { art, text } = view;
  const top = hkArt(art, "ui/corner-top-left");
  const bottom = hkArt(art, "ui/corner-bottom-left");
  return (
    <>
      <img className="vc tl" src={top} alt="" draggable={false} />
      <img className="vc tr" src={top} alt="" draggable={false} />
      <img className="vc bl" src={bottom} alt="" draggable={false} />
      <img className="vc br" src={bottom} alt="" draggable={false} />
      <header className="wm-head">
        <h1>{text.extra("PANE_MAP")}</h1>
      </header>
    </>
  );
}

function Charted({
  view,
  map,
  variant,
  label,
}: Readonly<{ view: HkView; map: HkMap; variant: Variant; label: string }>) {
  const { art, text } = view;
  const [picked, setPicked] = useState<string | null>(null);
  const areas = shownAreas(map);
  const has = (id: string | null) => areas.some((area) => area.id === id);
  const here = map.mapZone ? (ZONE_AREA[map.mapZone] ?? null) : null;
  let current: string | null = has(here) ? here : null;
  if (has(picked)) current = picked;

  const small = variant === "small";
  const [width, height] = SIZES[variant];
  const { top, bottom } = small ? SMALL_FRAME : FRAME;
  const k = Math.min(
    (width - SIDE_MARGIN) / HK_MAP_WIDTH,
    (height - top - bottom) / HK_MAP_HEIGHT
  );
  const pick = (id: string | null) => {
    if (id && has(id)) setPicked(id);
  };
  const onClick = (event: MouseEvent<HTMLDivElement>) => {
    if (event.detail !== 0) {
      pick(areaUnder(event));
      return;
    }
    const button = (event.target as Element).closest<HTMLElement>(".wm-area");
    pick(button?.dataset.id ?? null);
  };
  const onFocus = (event: FocusEvent<HTMLDivElement>) => {
    const target = event.target as HTMLElement;
    if (target.matches(":focus-visible")) pick(target.dataset.id ?? null);
  };

  return (
    <Card variant={variant} label={label}>
      <Frame view={view} />
      <div
        className="wm-map"
        role="presentation"
        style={{
          left: px((width - HK_MAP_WIDTH * k) / 2),
          top: px(top),
          width: px(HK_MAP_WIDTH * k),
          height: px(HK_MAP_HEIGHT * k),
        }}
        onClick={onClick}
        onFocus={onFocus}
      >
        {areas.map((area) => {
          const [x, y, w, h] = area.box;
          return (
            <button
              key={area.id}
              type="button"
              className="wm-area"
              data-id={area.id}
              aria-pressed={current === area.id}
              aria-label={text.mapArea(area.id).name}
              style={{
                left: px(x * k),
                top: px(y * k),
                width: px(w * k),
                height: px(h * k),
              }}
            >
              <img
                src={hkArt(art, `game/map/${area.id}`)}
                alt=""
                draggable={false}
              />
            </button>
          );
        })}
        {small
          ? null
          : areas.flatMap((area) =>
              text.mapArea(area.id).lines.map(([y, line]) => (
                <span
                  key={`${area.id}-${y}`}
                  className={cn("wm-name", { "is-on": current === area.id })}
                  aria-hidden="true"
                  style={{
                    left: px(area.x * k),
                    top: px(y * k),
                    fontSize: px(Math.max(MIN_NAME_SIZE, area.em * k)),
                  }}
                >
                  {line}
                </span>
              ))
            )}
      </div>
      {small ? (
        <p className="wm-pick" aria-live="polite">
          {current ? text.mapArea(current).name : ""}
        </p>
      ) : null}
      <p className="wm-n">
        {text.ui("Maps")} <b>{map.areaMaps.length}</b> / {MAP_TOTAL}
      </p>
    </Card>
  );
}

function MapCard({ view }: Readonly<{ view: HkView }>) {
  const { art, text } = view;
  const map = readHkMap(view.data);
  const variant = variantOf(view.variant);
  const label = text.ui(
    "Hollow Knight map: {0} of {1} area maps owned",
    map.hasMap ? map.areaMaps.length : 0,
    MAP_TOTAL
  );

  if (variant === "count") {
    return <Count view={view} map={map} label={label} />;
  }
  if (map.hasMap) {
    return (
      <Charted
        key={view.slot}
        view={view}
        map={map}
        variant={variant}
        label={label}
      />
    );
  }
  return (
    <Card variant={variant} label={label} role="img">
      <Frame view={view} />
      <div className="wm-none">
        <img src={hkArt(art, "game/ui/no-map")} alt="" draggable={false} />
        <h2>{text.ui("Hallownest is still uncharted.")}</h2>
        <p>{text.ui("Buy an area's map to see it here.")}</p>
      </div>
    </Card>
  );
}

export function HkMapWidget(props: Readonly<WidgetProps>) {
  return (
    <HollowKnightWidget
      {...props}
      type="g_hk_map"
      render={(view) => <MapCard view={view} />}
    />
  );
}
