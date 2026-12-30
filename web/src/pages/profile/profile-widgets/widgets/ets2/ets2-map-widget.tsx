import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type PointerEvent,
  type ReactElement,
} from "react";
import { useTranslation } from "react-i18next";
import {
  mapRecords,
  readFlag,
  readId,
  readNum,
  readOptionalNum,
} from "../slot-game/raw-read";
import { isRecord } from "../slot-game/slot-section";
import { useEts2Geometry } from "./ets2-map-data";
import {
  BOUNDS,
  clamp,
  MapPainter,
  U_MIN,
  type MapPlace,
  type MapStop,
  type MapView,
} from "./ets2-map-painter";
import type { Ets2Names } from "./ets2-names";
import { routePaths, type RoutePoint } from "./ets2-routes";
import { ets2Widget, type Ets2View } from "./ets2-widget";

const WHEEL_ZOOM = 0.0015;
const ZOOM_STEP = 1.6;
const DRAG_SLOP = 3;
const FLAG_HEIGHT = 17;
const COLUMN_PX = 190;
const PAN_STEP = 0.25;
const FAR_ZOOM = 300;
const FIT_PADDING_X = 112;
const FIT_PADDING_Y = 76;
const FIT_MIN_UNITS = 6;
const FIT_OFFSET_Y = 5;
const MIN_PIXEL_RATIO = 2;
const MAX_PIXEL_RATIO = 3;
const TIP_MAX_WIDTH = 220;
const TIP_MARGIN = 24;
const PIN_VIEW_MARGIN = 8;
const JOB_VIEW_MARGIN = 40;
const COUNTRY_MAX_COLUMNS = 4;
const COUNTRY_PADDING = 48;
const LOGO_WIDTH_FAR = 44;
const LOGO_WIDTH_NEAR = 64;

interface City {
  id: string;
  visits: number;
  depots: number;
  dealer: boolean;
  recruit: boolean;
  port: boolean;
  garage: { size: string; trucks: number; drivers: number } | null;
}

interface Job {
  from: string;
  to: string;
  company: string;
  distance: number | null;
}

interface WorldMap {
  hq: string;
  explored: number | null;
  distance: number;
  deliveries: number;
  money: number | null;
  cities: City[];
  routes: [string, string][];
  job: Job | null;
}

const readCity = (city: Record<string, unknown>): City | null => {
  const id = readId(city, "id");
  if (!id) return null;
  const garage = isRecord(city.garage) ? city.garage : null;
  return {
    id,
    visits: readNum(city, "visits"),
    depots: readNum(city, "depots"),
    dealer: readFlag(city, "dealer"),
    recruit: readFlag(city, "recruit"),
    port: readFlag(city, "port"),
    garage: garage && {
      size: readId(garage, "size"),
      trucks: readNum(garage, "trucks"),
      drivers: readNum(garage, "drivers"),
    },
  };
};

const readRoutes = (value: unknown): [string, string][] =>
  Array.isArray(value)
    ? value.flatMap((pair) =>
        Array.isArray(pair) &&
        typeof pair[0] === "string" &&
        typeof pair[1] === "string"
          ? [[pair[0], pair[1]] as [string, string]]
          : []
      )
    : [];

const readWorldMap = (data: Record<string, unknown>): WorldMap => {
  const job = isRecord(data.job) ? data.job : null;
  return {
    hq: readId(data, "hqCity"),
    explored: readOptionalNum(data, "exploredPercent"),
    distance: readNum(data, "distanceKm"),
    deliveries: readNum(data, "deliveries"),
    money: readOptionalNum(data, "money"),
    cities: mapRecords(data.cities, readCity),
    routes: readRoutes(data.routes),
    job: job && {
      from: readId(job, "from"),
      to: readId(job, "to"),
      company: readId(job, "company"),
      distance: readOptionalNum(job, "distanceKm"),
    },
  };
};

const placeOf = (names: Ets2Names, id: string): MapPlace | null => {
  const city = Object.hasOwn(names.cities, id) ? names.cities[id] : null;
  if (!city) return null;
  const [name, x, y, , rank, kind] = city;
  return { name, x, y, rank, kind };
};

const pointOf = (names: Ets2Names, id: string): RoutePoint | null => {
  const city = Object.hasOwn(names.cities, id) ? names.cities[id] : null;
  if (!city) return null;
  const [, x, y, , , , node] = city;
  return { node, x: x * 2, y: y * 2 };
};

const allPlaces = (names: Ets2Names) => {
  const places = new Map<string, MapPlace>();
  for (const id of Object.keys(names.cities)) {
    const place = placeOf(names, id);
    if (place) places.set(place.name, place);
  }
  return [...places.values()];
};

const companyName = (token: string) =>
  token
    .replace(/_[a-z]{2,3}$/, "")
    .split("_")
    .map((word) => word.charAt(0).toUpperCase() + word.slice(1))
    .join(" ");

const countryOf = (names: Ets2Names, id: string) =>
  Object.hasOwn(names.cities, id) ? names.cities[id][3] : "";

function useRegionName() {
  const { i18n } = useTranslation("user_profile");
  return useMemo(() => {
    const regions = new Intl.DisplayNames([i18n.language], { type: "region" });
    return (code: string) => {
      try {
        return regions.of(code) ?? code;
      } catch {
        return code;
      }
    };
  }, [i18n.language]);
}

function exploredView(
  stops: MapStop[],
  job: { x: number; y: number } | null,
  w: number,
  h: number
): MapView {
  const points = stops.map((stop) => stop.place);
  const all = job ? [...points, job] : points;
  const xs = all.map((point) => point.x);
  const ys = all.map((point) => point.y);
  const [x0, y0, x1, y1] = all.length
    ? [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)]
    : BOUNDS;
  const u = Math.max(
    (x1 - x0) / (w - FIT_PADDING_X),
    (y1 - y0) / (h - FIT_PADDING_Y),
    FIT_MIN_UNITS
  );
  return { u, cx: (x0 + x1) / 2, cy: (y0 + y1) / 2 - FIT_OFFSET_Y * u };
}

function fitView(next: MapView, w: number, h: number): MapView {
  const uMax = Math.min(
    (BOUNDS[2] - BOUNDS[0]) / w,
    (BOUNDS[3] - BOUNDS[1]) / h
  );
  const u = clamp(next.u, U_MIN, uMax);
  const hw = (w / 2) * u;
  const hh = (h / 2) * u;
  return {
    u,
    cx: clamp(next.cx, BOUNDS[0] + hw, BOUNDS[2] - hw),
    cy: clamp(next.cy, BOUNDS[1] + hh, BOUNDS[3] - hh),
  };
}

const shownScale = (element: HTMLElement | null) =>
  element?.offsetWidth
    ? element.getBoundingClientRect().width / element.offsetWidth
    : 1;

type Hover = number | "job" | null;

function WorldMapCard({
  map,
  view,
}: Readonly<{ map: WorldMap; view: Ets2View }>) {
  const { art, names, text, box, scale } = view;
  const { t } = text;
  const { i18n } = useTranslation("user_profile");
  const regionName = useRegionName();
  const w = Math.round(box.w * scale);
  const h = Math.round(box.h * scale);
  const rootRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const geometry = useEts2Geometry(art.src("map"), art.src("graph"), rootRef);
  const [chosen, setChosen] = useState<MapView | null>(null);
  const [hover, setHover] = useState<Hover>(null);
  const [dragging, setDragging] = useState(false);
  const [modal, setModal] = useState(false);
  const [painter, setPainter] = useState<MapPainter | null>(null);
  const [, setFrame] = useState(0);
  const exploredRef = useRef<HTMLButtonElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const wasOpen = useRef(false);
  const drag = useRef<{
    px: number;
    py: number;
    from: MapView;
    moved: boolean;
  } | null>(null);

  const scene = useMemo(() => {
    const stops = map.cities.flatMap((city) => {
      const place = placeOf(names, city.id);
      return place
        ? [
            {
              city,
              place,
              visits: city.visits,
              depots: city.depots,
              hq: city.id === map.hq,
            },
          ]
        : [];
    });
    const target = map.job ? placeOf(names, map.job.to) : null;
    return { stops, places: allPlaces(names), job: target };
  }, [map, names]);

  const at = useMemo(
    () => fitView(chosen ?? exploredView(scene.stops, scene.job, w, h), w, h),
    [chosen, scene, w, h]
  );

  useEffect(() => setChosen(null), [scene, w, h]);

  useEffect(() => {
    if (!geometry) return;
    const pair = (from: string, to: string) => {
      const a = pointOf(names, from);
      const b = pointOf(names, to);
      return a && b ? ([a, b] as [RoutePoint, RoutePoint]) : null;
    };
    const delivered = map.routes.flatMap(([from, to]) => {
      const found = pair(from, to);
      return found ? [found] : [];
    });
    const current = map.job ? pair(map.job.from, map.job.to) : null;
    const next = new MapPainter(geometry, scene, {
      delivered: routePaths(geometry, delivered),
      job: current ? routePaths(geometry, [current]) : null,
    });
    setPainter(next);
    return () => next.destroy();
  }, [geometry, scene, map, names]);

  useEffect(() => {
    if (modal) closeRef.current?.focus();
    else if (wasOpen.current) exploredRef.current?.focus();
    wasOpen.current = modal;
  }, [modal]);

  const repaint = useCallback(() => setFrame((frame) => frame + 1), []);

  useEffect(() => {
    if (!painter) return;
    let cancelled = false;
    document.fonts
      ?.load("500 12px 'ETS2 Rubik'")
      .then(() => {
        if (cancelled) return;
        painter.forgetLabels();
        repaint();
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [painter, repaint]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !painter) return;
    const frame = requestAnimationFrame(() => {
      const dpr = clamp(
        (window.devicePixelRatio || 1) * shownScale(rootRef.current),
        MIN_PIXEL_RATIO,
        MAX_PIXEL_RATIO
      );
      painter.paint(canvas, at, { w, h, dpr }, repaint);
    });
    return () => cancelAnimationFrame(frame);
  });

  const move = useCallback(
    (next: MapView) => {
      setChosen(fitView(next, w, h));
      setHover(null);
    },
    [w, h]
  );

  const zoomed = useCallback(
    (factor: number, px = w / 2, py = h / 2) => {
      const next = fitView({ ...at, u: at.u / factor }, w, h);
      if (next.u === at.u) return false;
      move({
        u: next.u,
        cx: at.cx + (px - w / 2) * (at.u - next.u),
        cy: at.cy + (py - h / 2) * (at.u - next.u),
      });
      return true;
    },
    [at, w, h, move]
  );

  const point = (element: HTMLElement, x: number, y: number) => {
    const rect = element.getBoundingClientRect();
    const k = element.offsetWidth ? rect.width / element.offsetWidth : 1;
    return [(x - rect.left) / k, (y - rect.top) / k];
  };

  useEffect(() => {
    const root = rootRef.current;
    if (!root || modal) return;
    const onWheel = (event: WheelEvent) => {
      const [px, py] = point(root, event.clientX, event.clientY);
      painter?.zooming();
      if (zoomed(Math.exp(-event.deltaY * WHEEL_ZOOM), px, py)) {
        event.preventDefault();
      }
    };
    root.addEventListener("wheel", onWheel, { passive: false });
    return () => root.removeEventListener("wheel", onWheel);
  }, [zoomed, painter, modal]);

  const onPointerDown = (event: PointerEvent<HTMLDivElement>) => {
    if (modal || (event.target as Element).closest("button")) return;
    const [px, py] = point(event.currentTarget, event.clientX, event.clientY);
    drag.current = { px, py, from: at, moved: false };
    event.currentTarget.setPointerCapture(event.pointerId);
  };

  const onPointerMove = (event: PointerEvent<HTMLDivElement>) => {
    const start = drag.current;
    if (!start) return;
    const [px, py] = point(event.currentTarget, event.clientX, event.clientY);
    const dx = px - start.px;
    const dy = py - start.py;
    if (!start.moved && Math.abs(dx) + Math.abs(dy) < DRAG_SLOP) return;
    start.moved = true;
    setDragging(true);
    move({
      u: start.from.u,
      cx: start.from.cx - dx * start.from.u,
      cy: start.from.cy - dy * start.from.u,
    });
  };

  const onPointerEnd = () => {
    drag.current = null;
    setDragging(false);
  };

  const onKeyDown = (event: KeyboardEvent) => {
    const step = Math.min(w, h) * PAN_STEP * at.u;
    const moves: Record<string, [number, number]> = {
      ArrowLeft: [-step, 0],
      ArrowRight: [step, 0],
      ArrowUp: [0, -step],
      ArrowDown: [0, step],
    };
    if (event.key === "Tab" && modal) {
      const next =
        document.activeElement === closeRef.current ? listRef : closeRef;
      next.current?.focus();
    } else if (event.key === "Escape" && modal) setModal(false);
    else if (event.key === "+" || event.key === "=") zoomed(ZOOM_STEP);
    else if (event.key === "-") zoomed(1 / ZOOM_STEP);
    else if (moves[event.key] && !modal) {
      const [dx, dy] = moves[event.key];
      move({ ...at, cx: at.cx + dx, cy: at.cy + dy });
    } else return;
    event.preventDefault();
  };

  const k = 1 / at.u;
  const sx = (x: number) => (x - at.cx) * k + w / 2;
  const sy = (y: number) => (y - at.cy) * k + h / 2;
  const inView = (x: number, y: number, margin: number) =>
    x > -margin && y > -margin && x < w + margin && y < h + margin;
  const far = at.u * 10 > FAR_ZOOM;
  const shownHover = dragging ? null : hover;
  const jobAt = scene.job && { x: sx(scene.job.x), y: sy(scene.job.y) };
  const company = map.job ? companyName(map.job.company) : "";
  const known =
    map.job && Object.hasOwn(names.companies, map.job.company)
      ? names.companies[map.job.company]
      : null;
  const jobName = known?.[0] ?? (company || scene.job?.name || "");
  const jobLogo = known ? art.src(known[1]) : undefined;
  const logoWidth = far ? LOGO_WIDTH_FAR : LOGO_WIDTH_NEAR;

  const tipWidth = Math.min(TIP_MAX_WIDTH, w - TIP_MARGIN);
  const tipStyle = (x: number, y: number) => {
    const half = tipWidth / 2 + 4;
    const up = y > h * 0.5;
    return {
      left: clamp(x, half, w - half),
      top: up ? y - 14 : y + 14,
      maxWidth: tipWidth,
      transform: `translate(-50%, ${up ? "-100%" : "0"})`,
    };
  };

  let tip: ReactElement | null = null;
  if (shownHover === "job" && jobAt && map.job && scene.job) {
    tip = (
      <div
        className="ets2-map__tip"
        role="tooltip"
        style={tipStyle(jobAt.x, jobAt.y)}
      >
        <div>
          <b>{jobName}</b>
          <span>{t("widget_ets2_current_job")}</span>
        </div>
        <span>
          {t("widget_ets2_job_route", {
            from: placeOf(names, map.job.from)?.name ?? map.job.from,
            to: scene.job.name,
          })}
        </span>
        {map.job.distance !== null && (
          <dl>
            <dt>{t("widget_ets2_planned_route")}</dt>
            <dd>
              {t("widget_ets2_km", { km: text.number(map.job.distance) })}
            </dd>
          </dl>
        )}
      </div>
    );
  } else if (typeof shownHover === "number" && scene.stops[shownHover]) {
    const { city, place, hq } = scene.stops[shownHover];
    const rows: [string, string][] = [
      [t("widget_ets2_visits"), text.number(city.visits)],
      [t("widget_ets2_depots"), text.number(city.depots)],
    ];
    if (city.garage) {
      rows.push([
        t(`widget_ets2_garage_${city.garage.size}`, {
          defaultValue: t("widget_ets2_garage_unknown"),
        }),
        `${t("widget_ets2_trucks", { count: city.garage.trucks })}, ${t(
          "widget_ets2_drivers",
          { count: city.garage.drivers }
        )}`,
      ]);
    }
    if (city.dealer) {
      rows.push([t("widget_ets2_dealer"), t("widget_ets2_unlocked")]);
    }
    if (city.recruit) {
      rows.push([t("widget_ets2_agency"), t("widget_ets2_unlocked")]);
    }
    if (city.port) rows.push([t("widget_ets2_port"), t("widget_ets2_used")]);
    tip = (
      <div
        className="ets2-map__tip"
        role="tooltip"
        style={tipStyle(sx(place.x), sy(place.y))}
      >
        <div>
          <b>{place.name}</b>
          <span>{regionName(countryOf(names, city.id))}</span>
        </div>
        {hq && <span>{t("widget_ets2_headquarters")}</span>}
        <dl>
          {rows.flatMap(([label, value]) => [
            <dt key={`${label}-label`}>{label}</dt>,
            <dd key={label}>{value}</dd>,
          ])}
        </dl>
      </div>
    );
  }

  const countries = names.countries
    .map(([code, total], index) => ({
      code,
      total,
      index,
      name: regionName(code),
      seen: new Set(
        scene.stops
          .filter((stop) => countryOf(names, stop.city.id) === code)
          .map((stop) => stop.place.name)
      ).size,
    }))
    .filter((country) => country.seen)
    .sort((a, b) => b.seen - a.seen || a.name.localeCompare(b.name));
  const columns = clamp(
    Math.floor((w - COUNTRY_PADDING) / COLUMN_PX),
    1,
    COUNTRY_MAX_COLUMNS
  );
  const flags = art.src("flags");
  const explored =
    map.explored === null
      ? "—"
      : `${new Intl.NumberFormat(i18n.language, {
          maximumFractionDigits: 2,
        }).format(map.explored)}%`;

  return (
    <div
      ref={rootRef}
      className="ets2-map"
      style={{
        width: w,
        height: h,
        transform: `scale(${1 / scale})`,
        cursor: dragging ? "grabbing" : "grab",
        touchAction: modal ? "auto" : "none",
      }}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerEnd}
      onPointerCancel={onPointerEnd}
      onKeyDown={onKeyDown}
    >
      <div className="ets2-map__content" inert={modal}>
        <div
          className="ets2-map__land"
          style={{
            transform: `translate(${w / 2 - at.cx * k}px, ${h / 2 - at.cy * k}px) scale(${k * 10})`,
          }}
        >
          <img src={art.src("map_bg")} alt="" draggable={false} />
        </div>
        <canvas
          ref={canvasRef}
          aria-hidden="true"
          style={{ width: w, height: h }}
        />

        {geometry &&
          scene.stops.map((stop, index) => {
            const x = sx(stop.place.x);
            const y = sy(stop.place.y);
            if (!inView(x, y, PIN_VIEW_MARGIN)) return null;
            let kind = "";
            if (stop.hq && stop.city.garage) {
              kind = `garage_${stop.city.garage.size}`;
            } else if (stop.city.port) kind = "ferry_port";
            const icon = kind && !far ? art.src(kind) : undefined;
            const halo = `0 0 0 ${shownHover === index ? 2 : 0}px rgba(255,255,255,.85)`;
            return (
              <button
                key={stop.city.id}
                type="button"
                className="ets2-map__pin"
                aria-label={t("widget_ets2_pin", {
                  city: stop.place.name,
                  count: stop.city.visits,
                })}
                style={{ left: x, top: y, zIndex: icon ? 2 : 1 }}
                onMouseEnter={() => setHover(index)}
                onFocus={() => setHover(index)}
                onMouseLeave={() => setHover(null)}
                onBlur={() => setHover(null)}
              >
                {icon ? (
                  <img
                    src={icon}
                    alt=""
                    draggable={false}
                    style={{ boxShadow: halo }}
                  />
                ) : (
                  <i style={{ boxShadow: halo }} />
                )}
              </button>
            );
          })}

        {geometry && jobAt && inView(jobAt.x, jobAt.y, JOB_VIEW_MARGIN) && (
          <button
            type="button"
            className="ets2-map__job"
            aria-label={t("widget_ets2_job_pin", {
              company: jobName,
              city: scene.job?.name,
            })}
            style={{
              left: jobAt.x,
              top: jobAt.y,
              boxShadow: `0 0 0 ${shownHover === "job" ? 2 : 0}px rgba(255,255,255,.85)`,
            }}
            onMouseEnter={() => setHover("job")}
            onFocus={() => setHover("job")}
            onMouseLeave={() => setHover(null)}
            onBlur={() => setHover(null)}
          >
            {jobLogo ? (
              <img
                src={jobLogo}
                alt=""
                draggable={false}
                style={{ width: logoWidth, height: logoWidth / 4 }}
              />
            ) : (
              <span>
                <svg
                  width="10"
                  height="12"
                  viewBox="0 0 10 12"
                  aria-hidden="true"
                >
                  <path d="M1.5 11.5V1M1.5 1.5h6.5l-1.6 2.2L8 6H1.5" />
                </svg>
                {jobName}
              </span>
            )}
          </button>
        )}

        {scene.stops.length === 0 && (
          <div className="ets2-map__empty">{t("widget_ets2_no_cities")}</div>
        )}

        <button
          ref={exploredRef}
          type="button"
          className="ets2-map__button ets2-map__explored"
          aria-haspopup="dialog"
          aria-label={t("widget_ets2_explored_label", { percent: explored })}
          onClick={() => {
            setModal(true);
            setHover(null);
          }}
        >
          <span>{t("widget_ets2_explored")}</span>
          <b>{explored}</b>
          <svg width="8" height="12" viewBox="0 0 8 12" aria-hidden="true">
            <path d="M1.5 1.5 6 6l-4.5 4.5" />
          </svg>
        </button>

        <div className="ets2-map__zoom">
          <button
            type="button"
            className="ets2-map__button"
            aria-label={t("widget_ets2_zoom_out")}
            onClick={() => zoomed(1 / ZOOM_STEP)}
          >
            <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true">
              <path d="M2.5 7h9" />
            </svg>
          </button>
          <button
            type="button"
            className="ets2-map__button"
            aria-label={t("widget_ets2_zoom_in")}
            onClick={() => zoomed(ZOOM_STEP)}
          >
            <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true">
              <path d="M7 2.5v9M2.5 7h9" />
            </svg>
          </button>
        </div>

        {tip}
      </div>

      {modal && (
        <div className="ets2-map__veil">
          <div
            className="ets2-map__dialog"
            role="dialog"
            aria-modal="true"
            aria-label={t("widget_ets2_exploration")}
          >
            <div className="ets2-map__dialog-head">
              <b>{t("widget_ets2_exploration")}</b>
              <span>
                {countries.length
                  ? t("widget_ets2_countries", {
                      count: countries.length,
                      total: names.countries.length,
                    })
                  : t("widget_ets2_no_countries")}
              </span>
              <button
                ref={closeRef}
                type="button"
                className="ets2-map__button"
                aria-label={t("widget_ets2_close")}
                onClick={() => setModal(false)}
              >
                <svg
                  width="14"
                  height="14"
                  viewBox="0 0 14 14"
                  aria-hidden="true"
                >
                  <path d="M2.5 2.5l9 9M11.5 2.5l-9 9" />
                </svg>
              </button>
            </div>
            <div
              ref={listRef}
              tabIndex={0}
              className="ets2-map__countries"
              style={{
                gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))`,
              }}
            >
              {countries.map((country) => (
                <div key={country.code}>
                  <i>
                    {flags && (
                      <img
                        src={flags}
                        alt=""
                        draggable={false}
                        style={{
                          height: names.countries.length * FLAG_HEIGHT,
                          marginTop: -country.index * FLAG_HEIGHT,
                        }}
                      />
                    )}
                  </i>
                  <span>{country.name}</span>
                  <em>
                    ({country.seen}/{country.total})
                  </em>
                </div>
              ))}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

export const Ets2MapWidget = ets2Widget({
  type: "g_ets2_map",
  needsNames: true,
  hasControls: true,
  read: (data) => readWorldMap(data),
  summary: (map, { t, number }) =>
    t("widget_ets2_map_summary", {
      cities: number(map.cities.length),
      km: number(map.distance),
      deliveries: number(map.deliveries),
    }),
  render: (map, view) => <WorldMapCard map={map} view={view} />,
});
