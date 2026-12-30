import type { Box } from "./p3r-text";

export type AtlasName = "c" | "a" | "en" | "pt";

export interface SaveRow {
  month: number;
  day: number;
  weekday: number | null;
  time: number | null;
  moon: number | null;
  level: number;
  difficulty: number | null;
  seconds: number;
  name: string;
  place: string;
  cleared: boolean;
  aigis: boolean;
}

export interface SavesScene {
  atlas: Record<AtlasName, Record<string, Box>>;
  images: Partial<Record<AtlasName, HTMLImageElement>>;
  language: "en" | "pt";
  rows: ReadonlyMap<number, SaveRow>;
  count: number;
  selected: number;
  scroll: number;
  view: SavesView;
}

export interface SavesView {
  phone: boolean;
  zoom: number;
  width: number;
  height: number;
}

const ROW_STEP = 130;
const FIRST_ROW_Y = 144;
const WIDE = {
  x0: 198,
  width: 1400,
  selectedX: 138,
  selectedWidth: 1400,
  placeBar: 738,
};
const PHONE = {
  x0: 70,
  width: 1110,
  selectedX: 22,
  selectedWidth: 1158,
  placeBar: 516,
};
const WIDE_VIEW = { phone: false, zoom: 0.36875, width: 1920, height: 944 };
const PHONE_ZOOM = 0.295;

export function savesView(width: number, height: number, phone: boolean) {
  if (!width) return WIDE_VIEW;
  const zoom = phone ? PHONE_ZOOM : WIDE_VIEW.zoom;
  return {
    phone,
    zoom,
    width: phone ? width / zoom : WIDE_VIEW.width,
    height: height / zoom,
  };
}

export const visibleRows = (view: SavesView) =>
  Math.floor((view.height - FIRST_ROW_Y) / ROW_STEP);
const tints = new Map<string, HTMLCanvasElement>();

type Align = "left" | "right" | "centre";

function sprite(scene: SavesScene, key: string) {
  const name: AtlasName =
    (scene.atlas.c[key] && "c") ||
    (scene.atlas.a[key] && "a") ||
    scene.language;
  const image = scene.images[name];
  const box = scene.atlas[name][key];
  return image && box ? { image, box, name } : null;
}

function tinted(scene: SavesScene, key: string, colour: string | null) {
  const found = sprite(scene, key);
  if (!found) return null;
  const id = `${found.image.src}|${key}|${colour}`;
  const cached = tints.get(id);
  if (cached) return cached;
  const [x, y, w, h] = found.box;
  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const context = canvas.getContext("2d");
  if (!context) return null;
  context.drawImage(found.image, x, y, w, h, 0, 0, w, h);
  if (colour) {
    context.globalCompositeOperation = "source-in";
    context.fillStyle = colour;
    context.fillRect(0, 0, w, h);
  }
  tints.set(id, canvas);
  return canvas;
}

export function paint(scene: SavesScene, canvas: HTMLCanvasElement) {
  const context = canvas.getContext("2d");
  if (!context) return;
  const { view } = scene;
  const { phone } = view;
  const place = phone ? PHONE : WIDE;
  const zoom =
    view.zoom * Math.min(2, Math.max(1, window.devicePixelRatio || 1));
  const width = Math.round(view.width * zoom);
  const height = Math.round(view.height * zoom);
  if (canvas.width !== width || canvas.height !== height) {
    canvas.width = width;
    canvas.height = height;
  }
  const x = context;

  const image = (
    key: string,
    colour: string | null,
    a: number,
    b: number,
    scale = 1,
    align: Align = "left"
  ) => {
    const source = tinted(scene, key, colour);
    if (!source) return 0;
    const w = source.width * scale;
    const h = source.height * scale;
    let left = a;
    if (align === "centre") left = a - w / 2;
    else if (align === "right") left = a - w;
    x.drawImage(source, left, align === "centre" ? b - h / 2 : b, w, h);
    return w;
  };

  const text = (
    value: string,
    colour: string,
    a: number,
    b: number,
    size: number,
    room: number,
    italic = false
  ) => {
    x.font = `${italic ? "italic " : ""}500 ${size}px "P3R Amr", "Segoe UI", sans-serif`;
    x.fillStyle = colour;
    const measured = x.measureText(value).width;
    x.save();
    x.translate(a, b);
    if (measured > room) x.scale(room / measured, 1);
    x.fillText(value, 0, 0);
    x.restore();
  };

  const number = (index: number, colour: string) => {
    const digits = String(index + 1);
    const size = digits.length > 1 ? 0.66 : 0.82;
    Array.from(digits, (digit, place) =>
      image(
        String(10 + Number(digit)),
        colour,
        (digits.length > 1 ? 6 : 16) + place * 19,
        3,
        size
      )
    );
  };

  const date = (
    row: SaveRow,
    cx: number,
    cy: number,
    size: number,
    colour: string
  ) => {
    const glyphs: [number, number][] = [];
    let at = 0;
    const days = Array.from(String(row.day), Number);
    const advance = (digit: number) => (digit === 1 ? 37 : 46);
    if (scene.language === "pt") {
      for (const digit of days) {
        glyphs.push([60 + digit, at]);
        at += advance(digit);
      }
      glyphs.push([40 + row.month, at + 2]);
      at += row.month > 9 ? 126 : 88;
    } else {
      const pad = row.month > 9 ? 22 : 46;
      glyphs.push([40 + row.month, -pad]);
      at = 130 - pad + 4;
      for (const digit of days) {
        glyphs.push([60 + digit, at]);
        at += advance(digit);
      }
    }
    at += 4;
    for (const [key, offset] of glyphs) {
      image(
        String(key),
        colour,
        cx + (offset - at / 2) * size,
        cy - 36 * size,
        size
      );
    }
  };

  const playTime = (
    seconds: number,
    right: number,
    top: number,
    size: number,
    colour: string,
    zero: string
  ) => {
    const hours = Math.floor(seconds / 3600);
    const minutes = String(Math.floor((seconds % 3600) / 60)).padStart(2, "0");
    let at = right;
    for (const char of Array.from(`${hours}:${minutes}`).reverse()) {
      if (char === ":") {
        at -= 13 * size;
        x.fillStyle = colour;
        x.fillRect(at + 3 * size, top + 15 * size, 7 * size, 7 * size);
        x.fillRect(at + 3 * size, top + 27 * size, 7 * size, 7 * size);
      } else {
        at -= 27 * size;
        image(String(10 + Number(char)), colour, at - 1, top, size);
      }
    }
    if (hours < 100) {
      at -= 27 * size;
      image("10", zero, at - 1, top, size);
    }
    return at;
  };

  const level = (
    row: SaveRow,
    name: string,
    a: number,
    top: number,
    size: number,
    colour: string,
    ink: string,
    room: number
  ) => {
    image("30", colour, a, top + 4 * size, size);
    const label = tinted(scene, "30", colour);
    let at = a + Math.min(label ? label.width : 40, 52) * size;
    for (const digit of String(row.level)) {
      image(String(20 + Number(digit)), colour, at, top, size);
      at += (digit === "1" ? 20 : 24) * size;
    }
    text(
      name,
      ink,
      at + 22 * size,
      top + 31 * size,
      39 * size,
      room - (at + 22 * size - a),
      true
    );
  };

  const plainRow = (index: number, picked: boolean) => {
    const row = scene.rows.get(index + 1);
    const shade = picked ? "#d8045a" : "#2b3170";
    const ink = picked ? "#ff9fc9" : "#7ab0ff";
    const back = picked ? "#fd005b" : "#1d1f5c";
    x.fillStyle = back;
    x.fillRect(0, 0, place.width, 120);
    image("8", ink, 0, 0);
    number(index, back);
    if (!row) {
      image("2", ink, 62, 22);
      return;
    }
    if (row.cleared) {
      image("1", ink, 68, 22);
      const clear = tinted(scene, "1", ink);
      const at = Math.max(68 + (clear ? clear.width : 600) * 0.98 + 30, 760);
      if (phone) return;
      level(row, row.name, at, 42, 0.9, ink, ink, 1110 - at);
      playTime(row.seconds, 1372, 42, 0.95, ink, shade);
      return;
    }
    date(row, row.month > 9 || row.day > 9 ? 149 : 133, 62, 0.8, ink);
    image("38", ink, 277, 64, 0.8, "centre");
    if (row.weekday !== null) {
      image(String(31 + row.weekday), back, 277, 55, 0.62, "centre");
    }
    if (row.time !== null) {
      image(String(row.time), ink, 381, 62, 0.94, "centre");
    }
    if (!row.aigis && row.moon !== null) {
      image(String(70 + row.moon), ink, 488, 61, 0.6, "centre");
    }
    text(row.place, ink, 584, 71, 41, 330);
    level(row, "", phone ? 950 : 1080, 45, 1, ink, ink, 130);
    if (!phone) playTime(row.seconds, 1369, 45, 1.04, ink, shade);
  };

  const pickedRow = (index: number) => {
    const row = scene.rows.get(index + 1);
    const white = "#ffffff";
    const blue = "#055bff";
    if (!row) {
      image("2", white, 128, 45);
      return;
    }
    if (row.cleared) {
      image("3", null, 0, 0);
      if (phone) return;
      level(row, row.name, 690, 113, 1, "#060606", "#060606", 405);
      const at = playTime(row.seconds, 1378, 113, 1, "#060606", "#999999");
      image("7", "#a8a8a8", at - 10, 122, 0.86, "right");
      return;
    }
    const shift = row.aigis ? 0 : -4;
    date(row, row.aigis ? 186 : phone ? 172 : 178, 81, 1, white);
    image("38", white, 340 + shift, 86, 1, "centre");
    if (row.weekday !== null) {
      image(String(31 + row.weekday), blue, 340 + shift, 73, 0.8, "centre");
    }
    if (row.time !== null) {
      image(String(row.time), white, 439 + shift, 82, 1, "centre");
    }
    if (!row.aigis && row.moon !== null) {
      image("100", "#eae600", 548, 83, 1, "centre");
      image(String(70 + row.moon), "#060606", 548, 83, 1, "centre");
    }
    x.fillStyle = "#060606";
    x.fillRect(626, 31, place.placeBar, 50);
    text(row.place, white, 643, 69, 38, place.placeBar - 34);
    if (row.difficulty !== null) {
      image(
        row.aigis && row.difficulty > 3 ? "x125" : String(121 + row.difficulty),
        null,
        place.selectedWidth - 156,
        77
      );
    }
    level(
      row,
      row.name,
      644,
      97,
      1,
      "#060606",
      "#060606",
      place.placeBar - (phone ? 290 : 110)
    );
    if (phone) return;
    const at = playTime(row.seconds, 1378, 95, 1, "#060606", "#999999");
    image("7", "#a8a8a8", at - 10, 101, 0.96, "right");
  };

  x.setTransform(zoom, 0, 0, zoom, 0, 0);
  x.clearRect(0, 0, view.width, view.height);
  x.imageSmoothingQuality = "high";
  x.textBaseline = "alphabetic";
  const { selected, scroll, count } = scene;
  const visible = visibleRows(view);
  const top = FIRST_ROW_Y + (selected - scroll) * ROW_STEP - 25;
  const band = FIRST_ROW_Y + (selected - scroll) * ROW_STEP - 35;
  for (
    let index = Math.max(0, scroll - 1);
    index < Math.min(count, scroll + visible);
    index++
  ) {
    const y = FIRST_ROW_Y + (index - scroll) * ROW_STEP;
    if (index === selected || y < 100 || y > view.height) continue;
    x.save();
    x.translate(place.x0, y);
    plainRow(index, false);
    x.restore();
  }
  if (selected < scroll - 1 || selected > scroll + visible) return;
  x.fillStyle = "#fd005b";
  x.fillRect(place.selectedX + 10, band, place.selectedWidth, 170);
  x.save();
  x.translate(place.selectedX, top);
  x.fillStyle = "#ffffff";
  x.fillRect(0, 0, place.selectedWidth, 170);
  x.fillStyle = "#055bff";
  x.beginPath();
  x.moveTo(0, 0);
  x.lineTo(722, 0);
  x.lineTo(462, 170);
  x.lineTo(0, 170);
  x.fill();
  x.beginPath();
  x.rect(0, 0, place.selectedWidth, 170);
  x.clip();
  pickedRow(selected);
  image("8", "#ffffff", 0, 0);
  number(selected, "#055bff");
  x.restore();
}
