import { unpack, type Ets2Geometry } from "./ets2-map-data";
import type { RoutePaths } from "./ets2-routes";

export const BOUNDS = [5760, 1740, 23350, 23080] as const;
export const U_MIN = 4;

const GOLD = "#ffc64c";
const RED = "#df420d";
const ROAD = "#707070";
const FONT = "px 'ETS2 Rubik', Rubik, 'Noto Sans', sans-serif";
const ZOOM_WINDOW_MS = 160;
const SETTLE_DELAY_MS = 180;
const CAPITALS_ONLY_ZOOM = 450;
const MAJOR_CITIES_ZOOM = 260;
const LARGE_CITIES_ZOOM = 130;
const TOWNS_ZOOM = 70;
const PREFAB_MAX_ZOOM = 160;
const ROAD_REFERENCE_ZOOM = 150;
const ROAD_ZOOM_CURVE = 0.35;
const ROAD_MIN_SCALE = 0.55;
const ROAD_MAX_SCALE = 1.5;
const ROAD_WIDTHS = [1, 1.6, 2.5];
const LARGE_LABEL_RANK = 2;
const MEDIUM_LABEL_RANK = 4;
const SMALL_TOWN_RANK = 6;
const MAJOR_CITY_RANK = 3;

export const clamp = (value: number, low: number, high: number) =>
  Math.min(Math.max(value, low), high);

export interface MapView {
  u: number;
  cx: number;
  cy: number;
}

export interface MapStage {
  w: number;
  h: number;
  dpr: number;
}

export interface MapPlace {
  name: string;
  x: number;
  y: number;
  rank: number;
  kind: number;
}

export interface MapStop {
  place: MapPlace;
  visits: number;
  depots: number;
  hq: boolean;
}

export interface MapScene {
  stops: MapStop[];
  places: MapPlace[];
  job: { name: string; x: number; y: number } | null;
}

export interface MapRoutes {
  delivered: RoutePaths;
  job: RoutePaths | null;
}

interface Label {
  text: string;
  x: number;
  y: number;
  size: number;
  color: string;
  dot: string;
  keep: boolean;
  radius: number;
}

interface PlacedLabel {
  label: Label;
  at: [number, number] | null;
  width: number;
  height: number;
}

type Box = [x: number, y: number, w: number, h: number];

const labelSize = (rank: number) => {
  if (rank <= LARGE_LABEL_RANK) return 14;
  return rank <= MEDIUM_LABEL_RANK ? 13 : 12;
};

function polyPath(flat: number[], close: boolean) {
  const path = new Path2D();
  for (let index = 0; index < flat.length;) {
    const count = flat[index];
    let x = flat[index + 1];
    let y = flat[index + 2];
    path.moveTo(x, y);
    for (let point = 1; point < count; point++) {
      x += flat[index + 1 + point * 2];
      y += flat[index + 2 + point * 2];
      path.lineTo(x, y);
    }
    if (close) path.closePath();
    index += 1 + count * 2;
  }
  return path;
}

const shownFrom = (place: MapPlace, gu: number) => {
  if (gu > CAPITALS_ONLY_ZOOM)
    return place.kind === 2 && place.rank <= MAJOR_CITY_RANK;
  if (gu > MAJOR_CITIES_ZOOM)
    return place.kind === 2 || place.rank <= LARGE_LABEL_RANK;
  if (gu > LARGE_CITIES_ZOOM)
    return place.kind === 2 || place.rank <= MEDIUM_LABEL_RANK;
  if (gu > TOWNS_ZOOM) return place.kind >= 1 || place.rank <= SMALL_TOWN_RANK;
  return true;
};

const setSpacing = (ctx: CanvasRenderingContext2D, size: number) => {
  if ("letterSpacing" in ctx) {
    ctx.letterSpacing = `${(size * 0.08).toFixed(2)}px`;
  }
};

export class MapPainter {
  private readonly cache = new Map<string, Path2D>();
  private layer: {
    u: number;
    dpr: number;
    x0: number;
    y0: number;
    x1: number;
    y1: number;
    canvas: HTMLCanvasElement;
  } | null = null;
  private labels: { u: number; placed: PlacedLabel[] } | null = null;
  private zoomUntil = 0;
  private settle = 0;

  constructor(
    private readonly geometry: Ets2Geometry,
    private readonly scene: MapScene,
    private readonly routes: MapRoutes
  ) {}

  zooming() {
    this.zoomUntil = performance.now() + ZOOM_WINDOW_MS;
  }

  forgetLabels() {
    this.labels = null;
  }

  destroy() {
    window.clearTimeout(this.settle);
  }

  paint(
    canvas: HTMLCanvasElement,
    view: MapView,
    stage: MapStage,
    repaint: () => void
  ) {
    const { w, h, dpr } = stage;
    const width = Math.round(w * dpr);
    const height = Math.round(h * dpr);
    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width;
      canvas.height = height;
    }
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const layer = this.layerFor(view, stage, repaint);
    const zoom = layer.u / view.u;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    ctx.drawImage(
      layer.canvas,
      ((layer.x0 - view.cx) / view.u + w / 2) * dpr,
      ((layer.y0 - view.cy) / view.u + h / 2) * dpr,
      layer.canvas.width * zoom,
      layer.canvas.height * zoom
    );
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    this.paintCities(ctx, view, stage);
  }

  private cached(key: string, build: () => Path2D) {
    let path = this.cache.get(key);
    if (!path) {
      path = build();
      this.cache.set(key, path);
    }
    return path;
  }

  private layerFor(view: MapView, stage: MapStage, repaint: () => void) {
    const { w, h, dpr } = stage;
    const old = this.layer;
    const covers =
      old &&
      old.dpr === dpr &&
      view.cx - (w / 2) * view.u >= old.x0 &&
      view.cy - (h / 2) * view.u >= old.y0 &&
      view.cx + (w / 2) * view.u <= old.x1 &&
      view.cy + (h / 2) * view.u <= old.y1;
    if (covers && old.u === view.u) return old;
    if (covers && performance.now() < this.zoomUntil) {
      window.clearTimeout(this.settle);
      this.settle = window.setTimeout(repaint, SETTLE_DELAY_MS);
      return old;
    }
    const x0 = Math.max(BOUNDS[0], view.cx - w * view.u);
    const x1 = Math.min(BOUNDS[2], view.cx + w * view.u);
    const y0 = Math.max(BOUNDS[1], view.cy - h * view.u);
    const y1 = Math.min(BOUNDS[3], view.cy + h * view.u);
    const canvas = old?.canvas ?? document.createElement("canvas");
    const layer = { u: view.u, dpr, x0, y0, x1, y1, canvas };
    const width = Math.ceil(((x1 - x0) / view.u) * dpr);
    const height = Math.ceil(((y1 - y0) / view.u) * dpr);
    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width;
      canvas.height = height;
    }
    this.paintLayer(canvas, layer);
    this.layer = layer;
    return layer;
  }

  private paintLayer(
    canvas: HTMLCanvasElement,
    layer: {
      u: number;
      dpr: number;
      x0: number;
      y0: number;
      x1: number;
      y1: number;
    }
  ) {
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const { cell, roads, prefabs, ferries } = this.geometry;
    const gu = layer.u * 10;
    const f = clamp(
      Math.pow(ROAD_REFERENCE_ZOOM / gu, ROAD_ZOOM_CURVE),
      ROAD_MIN_SCALE,
      ROAD_MAX_SCALE
    );
    const k = layer.dpr / layer.u;
    const px = layer.u * 2;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    ctx.setTransform(k / 2, 0, 0, k / 2, -layer.x0 * k, -layer.y0 * k);

    const cells: string[] = [];
    const lastColumn = Math.floor((layer.x1 * 2) / cell) + 1;
    const lastRow = Math.floor((layer.y1 * 2) / cell) + 1;
    for (let cy = Math.floor((layer.y0 * 2) / cell) - 1; cy <= lastRow; cy++) {
      for (
        let cx = Math.floor((layer.x0 * 2) / cell) - 1;
        cx <= lastColumn;
        cx++
      ) {
        cells.push(`${cx},${cy}`);
      }
    }

    ctx.fillStyle = ROAD;
    ctx.strokeStyle = ROAD;
    if (gu < PREFAB_MAX_ZOOM) {
      for (const key of cells) {
        const source = prefabs[key];
        if (source) {
          ctx.fill(
            this.cached(`p${key}`, () => polyPath(unpack(source), true))
          );
        }
      }
    }
    const widths = ROAD_WIDTHS.map((width) => width * f);
    widths.forEach((width, index) => {
      ctx.lineWidth = width * px;
      for (const key of cells) {
        const source = roads[index]?.[key];
        if (source) {
          ctx.stroke(
            this.cached(`${index}:${key}`, () =>
              polyPath(unpack(source), false)
            )
          );
        }
      }
    });

    ctx.strokeStyle = "#3d3d3d";
    ctx.lineWidth = clamp(f, 0.6, 1) * px;
    ctx.lineCap = "butt";
    ctx.setLineDash([5 * px, 4 * px]);
    ctx.stroke(
      this.cached("ferries", () => {
        const path = new Path2D();
        for (const line of ferries) {
          path.moveTo(line[0], line[1]);
          for (let index = 2; index < line.length; index += 2) {
            path.lineTo(line[index], line[index + 1]);
          }
        }
        return path;
      })
    );

    const { delivered, job } = this.routes;
    const dashed = (path: Path2D, color: string) => {
      ctx.strokeStyle = color;
      ctx.lineWidth = 1.5 * px;
      ctx.lineCap = "butt";
      ctx.setLineDash([5 * px, 4 * px]);
      ctx.stroke(path);
    };
    const solid = (path: Path2D, color: string, width: number) => {
      ctx.strokeStyle = color;
      ctx.lineWidth = width * px;
      ctx.lineCap = "round";
      ctx.setLineDash([]);
      ctx.stroke(path);
    };
    if (job) {
      dashed(job.ferry, RED);
      solid(job.road, RED, widths[2] * 1.2 + 1.2);
    }
    dashed(delivered.ferry, GOLD);
    solid(delivered.road, GOLD, widths[1] + 0.6);
    ctx.setLineDash([]);
  }

  private layoutLabels(ctx: CanvasRenderingContext2D, u: number) {
    if (this.labels?.u === u) return this.labels.placed;
    const k = 1 / u;
    const gu = u * 10;
    const boxes: Box[] = [];
    const hit = (box: Box) =>
      boxes.some(
        (other) =>
          box[0] < other[0] + other[2] &&
          other[0] < box[0] + box[2] &&
          box[1] < other[1] + other[3] &&
          other[1] < box[1] + box[3]
      );
    const { stops, places, job } = this.scene;
    const visited = new Set(stops.map((stop) => stop.place.name));
    const items: Omit<Label, "radius">[] = [...stops]
      .sort(
        (a, b) =>
          b.visits - a.visits ||
          Number(b.hq) - Number(a.hq) ||
          b.depots - a.depots
      )
      .map((stop) => ({
        text: stop.place.name,
        x: stop.place.x * k,
        y: stop.place.y * k,
        size: clamp(labelSize(stop.place.rank), 12, 13),
        color: GOLD,
        dot: GOLD,
        keep: true,
      }));
    if (job && !visited.has(job.name)) {
      items.push({
        text: job.name,
        x: job.x * k,
        y: job.y * k,
        size: 13,
        color: "#f0f1f7",
        dot: "#8c8c8c",
        keep: true,
      });
    }
    if (job) boxes.push([job.x * k - 34, job.y * k - 10, 68, 20]);
    places
      .filter(
        (place) =>
          !visited.has(place.name) &&
          job?.name !== place.name &&
          shownFrom(place, gu)
      )
      .sort((a, b) => b.kind - a.kind || a.rank - b.rank)
      .forEach((place) =>
        items.push({
          text: place.name,
          x: place.x * k,
          y: place.y * k,
          size: Math.min(13, labelSize(place.rank)),
          color: "#c9c9c9",
          dot: "#8c8c8c",
          keep: false,
        })
      );

    const labels: Label[] = items.map((item) => ({
      ...item,
      radius: item.size >= 13 ? 4.5 : 4,
    }));
    for (const label of labels) {
      if (!label.keep) continue;
      const side = label.radius * 2 + 6;
      boxes.push([
        label.x - label.radius - 3,
        label.y - label.radius - 3,
        side,
        side,
      ]);
    }
    const placed: PlacedLabel[] = [];
    for (const label of labels) {
      ctx.font = `500 ${label.size}${FONT}`;
      setSpacing(ctx, label.size);
      const width = ctx.measureText(label.text).width;
      const height = label.size + 2;
      const gap = label.radius + 5;
      const { x, y } = label;
      const tries: [number, number][] = [
        [x - width / 2, y - gap - height],
        [x - width / 2, y + gap],
        [x + gap + 1, y - height / 2],
        [x - gap - 1 - width, y - height / 2],
      ];
      if (label.keep) {
        tries.push(
          [x + 6 - width, y - gap - height],
          [x - 6, y - gap - height],
          [x + 6 - width, y + gap],
          [x - 6, y + gap]
        );
      }
      let at: [number, number] | null = null;
      for (const [left, top] of tries) {
        const box: Box = [left - 1, top - 1, width + 2, height + 2];
        if (!hit(box)) {
          boxes.push(box);
          at = [left, top];
          break;
        }
      }
      if (at || label.keep) placed.push({ label, at, width, height });
      if (at && !label.keep) {
        const side = label.radius * 2 + 4;
        boxes.push([x - label.radius - 2, y - label.radius - 2, side, side]);
      }
    }
    placed.reverse();
    this.labels = { u, placed };
    return placed;
  }

  private paintCities(
    ctx: CanvasRenderingContext2D,
    view: MapView,
    stage: MapStage
  ) {
    const placed = this.layoutLabels(ctx, view.u);
    const ox = stage.w / 2 - view.cx / view.u;
    const oy = stage.h / 2 - view.cy / view.u;
    ctx.textBaseline = "top";
    ctx.textAlign = "left";
    ctx.lineJoin = "round";
    for (const { label, at, width, height } of placed) {
      const x = label.x + ox;
      const y = label.y + oy;
      const { radius } = label;
      const left = at ? Math.min(x - radius, at[0] + ox) : x - radius;
      const right = at ? Math.max(x + radius, at[0] + ox + width) : x + radius;
      const top = at ? Math.min(y - radius, at[1] + oy) : y - radius;
      const bottom = at
        ? Math.max(y + radius, at[1] + oy + height)
        : y + radius;
      if (right < 0 || bottom < 0 || left > stage.w || top > stage.h) continue;
      ctx.beginPath();
      ctx.arc(x, y, radius, 0, Math.PI * 2);
      ctx.fillStyle = label.dot;
      ctx.fill();
      ctx.lineWidth = 1.25;
      ctx.strokeStyle = "rgba(0,0,0,.65)";
      ctx.stroke();
      if (!at) continue;
      ctx.font = `500 ${label.size}${FONT}`;
      setSpacing(ctx, label.size);
      ctx.lineWidth = 3;
      ctx.strokeStyle = "rgba(8,8,8,.9)";
      ctx.strokeText(label.text, at[0] + ox, at[1] + oy);
      ctx.fillStyle = label.color;
      ctx.fillText(label.text, at[0] + ox, at[1] + oy);
    }
    if ("letterSpacing" in ctx) ctx.letterSpacing = "0px";
  }
}
