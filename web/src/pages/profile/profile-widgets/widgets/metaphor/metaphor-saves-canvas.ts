import { pick, playTime, two, type MetaphorView } from "./metaphor-view";
import { DIFFICULTIES, TIMES_OF_DAY, WEEKDAYS } from "./metaphor-view";

export interface SaveSlot {
  slot: number;
  name: string;
  level: number;
  location: string;
  difficulty: string;
  timeOfDay: string;
  playTimeSeconds: number;
  month: number;
  day: number;
  weekday: string;
}

export interface SavesLayout {
  narrow: boolean;
  scale: number;
  width: number;
  height: number;
  x: number;
  row: number;
  visible: number;
}

export const ROW_STEP = 167.5;
export const ROW_TOP = 194;
const FIRST_ROW_EDGE = 190;
const ROW_HIT = 134;

export const savesLayout = (
  narrow: boolean,
  boxWidth: number,
  boxHeight: number
): SavesLayout => {
  const scale = narrow ? 0.29 : 0.36875;
  const width = boxWidth / scale;
  return {
    narrow,
    scale,
    width,
    height: boxHeight / scale,
    x: narrow ? 40 : 523,
    row: narrow ? width - 60 : width - 658,
    visible: narrow ? 5 : 4,
  };
};

const listBottom = (layout: SavesLayout) =>
  layout.narrow ? ROW_TOP + layout.visible * ROW_STEP : layout.height;

export const rowAt = (
  layout: SavesLayout,
  x: number,
  y: number,
  scroll: number
) => {
  if (
    x < layout.x ||
    x > layout.x + layout.row ||
    y < FIRST_ROW_EDGE ||
    y > listBottom(layout)
  ) {
    return -1;
  }
  const position = (y - ROW_TOP) / ROW_STEP + scroll;
  const index = Math.floor(position);
  return (position - index) * ROW_STEP < ROW_HIT ? index : -1;
};

export function placeName(view: MetaphorView, location: string) {
  const place =
    view.data.places[location] ??
    Object.values(view.data.places).find(([en]) => en === location);
  return place ? pick(view, place) : location;
}

export function slotLabel(
  view: MetaphorView,
  index: number,
  save: SaveSlot | undefined
) {
  const words = view.data.saves[view.isPt ? "pt" : "en"];
  const name = index ? `${view.t("widget_metaphor_slot")} ${index}` : words.au;
  if (!save) return `${name}: ${view.t("widget_metaphor_empty_slot")}`;
  return [
    name,
    save.month
      ? `${two(save.month)}/${two(save.day)} ${words.wd[WEEKDAYS.indexOf(save.weekday)] ?? ""} ${words.tm[TIMES_OF_DAY.indexOf(save.timeOfDay)] ?? ""}`
      : "",
    placeName(view, save.location),
    words.df[DIFFICULTIES.indexOf(save.difficulty)],
    `Lv ${save.level}`,
    save.name,
    `${words.pt} ${playTime(save.playTimeSeconds)}`,
  ]
    .filter(Boolean)
    .join(", ");
}

export interface SavesImages {
  atlas: HTMLImageElement;
  cursor: HTMLImageElement;
  tints: Map<string, HTMLCanvasElement>;
}

export interface SavesFrame {
  slots: Map<number, SaveSlot>;
  count: number;
  selected: number;
  scroll: number;
  cursorFrame: number;
  trail: { index: number; age: number }[];
}

export const TRAIL_MS = 67;
const CURSOR_FIRST_MS = 33;
const CURSOR_SECOND_MS = 58;
const CURSOR_INTRO_MS = 92;
const CURSOR_LOOP_STEP_MS = 100;

export function cursorFrameAt(view: MetaphorView, age: number) {
  const { e, n } = view.data.cursor;
  if (age < CURSOR_FIRST_MS) return 0;
  if (age < CURSOR_SECOND_MS) return 1;
  if (age < CURSOR_INTRO_MS) return 2;
  return e + (Math.floor((age - CURSOR_INTRO_MS) / CURSOR_LOOP_STEP_MS) % n);
}

const WHITE = "#ffffff";
const INK = "#4d4b4a";

export function drawSaves(
  context: CanvasRenderingContext2D,
  view: MetaphorView,
  layout: SavesLayout,
  images: SavesImages,
  frame: SavesFrame
) {
  const words = view.data.saves[view.isPt ? "pt" : "en"];
  const { narrow, width: canvasWidth, height, row: width } = layout;

  const tinted = (key: string, color: string) => {
    const glyph = view.data.atlas[key];
    if (!glyph || !images.atlas.naturalWidth) return null;
    const id = key + color;
    let out = images.tints.get(id);
    if (!out) {
      const [x, y, w, h] = glyph;
      out = document.createElement("canvas");
      out.width = w;
      out.height = h;
      const target = out.getContext("2d");
      if (!target) return null;
      target.drawImage(images.atlas, x, y, w, h, 0, 0, w, h);
      target.globalCompositeOperation = "source-in";
      target.fillStyle = color;
      target.fillRect(0, 0, w, h);
      images.tints.set(id, out);
    }
    return out;
  };

  const stamp = (
    key: string,
    color: string,
    x: number,
    y: number,
    w?: number,
    h?: number
  ) => {
    const glyph = tinted(key, color);
    if (glyph) {
      context.drawImage(glyph, x, y, w ?? glyph.width, h ?? glyph.height);
    }
  };

  const digits = (
    value: string,
    color: string,
    x: number,
    y: number,
    h: number,
    right = false
  ) => {
    let total = 0;
    const placed = Array.from(value).map((char) => {
      let w = ((view.data.atlas[char]?.[2] ?? 0) / 64) * h;
      if (char === "/") w = h * 0.86;
      if (char === ":") w = h * 0.42;
      const item = { char, offset: total, w };
      let advance = 0.985;
      if (char === "/") advance = 0.72;
      if (char === ":") advance = 1;
      total += w * advance;
      return item;
    });
    const start = right ? x - total : x;
    placed.forEach(({ char, offset, w }) => {
      if (char === "/") {
        stamp(
          "sl",
          color,
          start + offset - h * 0.1,
          y - h * 0.04,
          h * 0.82,
          h * 1.1
        );
      } else if (char === ":") {
        context.fillStyle = color;
        for (const at of [0.32, 0.74]) {
          context.beginPath();
          context.arc(
            start + offset + w / 2,
            y + h * at,
            h * 0.115,
            0,
            Math.PI * 2
          );
          context.fill();
        }
      } else {
        stamp(char, color, start + offset, y, w, h);
      }
    });
    return total;
  };

  const text = (
    value: string,
    color: string,
    x: number,
    y: number,
    size: number,
    max: number,
    align: "l" | "c" | "r" = "l"
  ) => {
    context.font = `${size}px MetaphorC, "Times New Roman", serif`;
    context.fillStyle = color;
    const measured = context.measureText(value).width;
    const squeeze = Math.min(1, max / (measured || 1));
    let at = x;
    if (align === "c") at = x - (measured * squeeze) / 2;
    if (align === "r") at = x - measured * squeeze;
    context.save();
    context.translate(at, y);
    context.scale(squeeze, 1);
    context.fillText(value, 0, 0);
    context.restore();
    return measured * squeeze;
  };

  const timeBox = (label: string) => {
    const top = 74;
    let right = 608;
    [1, -1].forEach((direction) => {
      const edge = direction > 0 ? 588 : right;
      context.fillStyle = WHITE;
      context.beginPath();
      if (direction > 0) {
        context.moveTo(edge + 8, top);
        context.lineTo(edge, top);
        context.lineTo(edge, top + 22);
        context.lineTo(edge + 8, top + 22);
        context.quadraticCurveTo(edge + 2, top + 11, edge + 8, top);
      } else {
        context.moveTo(edge, top);
        context.lineTo(edge + 8, top);
        context.lineTo(edge + 8, top + 22);
        context.lineTo(edge, top + 22);
        context.quadraticCurveTo(edge + 6, top + 11, edge, top);
      }
      context.fill();
      if (direction > 0) {
        right = 608 + text(label, WHITE, 602, 93, 25, narrow ? 130 : 200);
      }
    });
  };

  const drawRow = (index: number, selected: boolean) => {
    const save = frame.slots.get(index);
    const inner = Math.round(width * 0.65);
    if (!selected) {
      context.fillStyle = "rgba(8,16,17,0.42)";
      context.fillRect(140, 0, width - 146, 129);
    }
    stamp("ld", WHITE, 139, -1, width - 80, 3);
    stamp("ld", "rgba(255,255,255,.75)", 150, 127, width - 90, 2);
    if (selected) stamp("lf", WHITE, 0, 127, width + 4, 7);
    stamp("tb", index ? WHITE : "#5b7b8f", 0, 1, 150, 130);
    if (index) {
      stamp("no", "#5f5c5b", 4, 70, 41, 12);
      digits(two(index), "#5f5c5b", 43, 46, 37);
    } else {
      stamp("au", WHITE, 36, 24, 64, 64);
      text(words.au, WHITE, 68, 110, 18, 122, "c");
    }
    if (!save) {
      stamp("ld", "rgba(255,255,255,.4)", 168, 52, width - 200, 1.5);
      stamp("nn", "rgba(255,255,255,.42)", narrow ? 300 : 268, 76, 214, 38);
      return;
    }
    stamp("ln", "rgba(255,255,255,.85)", 169, 52, narrow ? 560 : 652, 2);
    text(
      placeName(view, save.location),
      WHITE,
      169,
      45,
      27.5,
      narrow ? 560 : 636
    );
    if (save.month) {
      digits(`${two(save.month)}/${two(save.day)}`, WHITE, 165, 64, 46);
      stamp("dp", WHITE, 411, 69, 167, 32);
      const weekday = words.wd[WEEKDAYS.indexOf(save.weekday)];
      if (weekday) text(weekday, INK, 494, 93, 25, 146, "c");
      const time = words.tm[TIMES_OF_DAY.indexOf(save.timeOfDay)];
      if (time) timeBox(time);
    }
    const difficulty = words.df[DIFFICULTIES.indexOf(save.difficulty)];
    if (difficulty) {
      stamp("df", WHITE, inner - 9, 3, 417 * (narrow ? 0.85 : 1), 24);
      text(difficulty, "#2c2a29", inner + 7, 22, 23, narrow ? 230 : 270);
    }
    const right = width - 45;
    stamp(
      "ln",
      "rgba(255,255,255,.8)",
      narrow ? width - 270 : width - 338,
      52,
      narrow ? 222 : 290,
      2
    );
    const timeWidth = digits(
      playTime(save.playTimeSeconds),
      WHITE,
      right,
      27,
      25,
      true
    );
    if (!narrow) {
      text(words.pt, WHITE, right - timeWidth - 7, 52, 20.5, 120, "r");
    }
    stamp("hn", WHITE, inner + 9, 63, narrow ? 200 : 246, 49);
    text(
      save.name,
      "#6b6867",
      inner + 9 + (narrow ? 100 : 125),
      97,
      27,
      narrow ? 178 : 226,
      "c"
    );
    const levelWidth = digits(two(save.level), WHITE, right, 68, 40, true);
    stamp(
      "lv",
      WHITE,
      narrow ? right - levelWidth - 36 : inner + 261,
      96,
      32,
      12
    );
  };

  const cursor = (index: number, y: number) => {
    const { w, h } = view.data.cursor;
    if (!images.cursor.naturalWidth) return;
    context.drawImage(
      images.cursor,
      0,
      index * (h + 1),
      w,
      h,
      narrow ? -86 : 340,
      y - 45,
      narrow ? canvasWidth + 130 : canvasWidth - 342,
      200
    );
  };

  const rowTop = (index: number) => ROW_TOP + (index - frame.scroll) * ROW_STEP;

  context.clearRect(0, 0, canvasWidth, height);
  context.textBaseline = "alphabetic";
  context.imageSmoothingQuality = "high";
  context.save();
  context.beginPath();
  context.rect(0, 0, canvasWidth, listBottom(layout));
  context.clip();

  frame.trail.forEach(({ index, age }) => {
    const progress = age / TRAIL_MS;
    const y = rowTop(index);
    if (progress >= 1 || y < 150 || y > height) return;
    const eaten = narrow
      ? 120 + progress * progress * 900
      : 560 + progress * progress * 1500;
    const left = narrow ? -86 : 340;
    const right = narrow ? canvasWidth + 50 : canvasWidth - 2;
    const still = view.data.cursor.e;
    context.save();
    context.beginPath();
    context.rect(left, y - 45, eaten - left, 200);
    context.clip();
    context.globalAlpha = 0.5 * (1 - progress);
    cursor(still, y);
    context.restore();
    context.save();
    context.beginPath();
    context.rect(eaten, y - 45, right - eaten, 200);
    context.clip();
    cursor(still, y);
    context.restore();
  });

  if (frame.selected >= 0) {
    const y = rowTop(frame.selected);
    if (y > 120 && y < height) cursor(frame.cursorFrame, y);
  }

  const first = Math.max(0, Math.floor(frame.scroll) - 1);
  const last = Math.min(
    frame.count,
    Math.ceil(frame.scroll) + layout.visible + 2
  );
  for (let index = first; index < last; index += 1) {
    const y = rowTop(index);
    const alpha = Math.max(0, Math.min(1, (y - 90) / 90));
    if (alpha <= 0 || y > height) continue;
    context.save();
    context.globalAlpha = alpha;
    context.translate(layout.x, y);
    drawRow(index, index === frame.selected);
    context.restore();
  }
  context.restore();
}
