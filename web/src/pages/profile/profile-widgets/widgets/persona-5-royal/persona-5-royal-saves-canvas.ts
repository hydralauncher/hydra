import { hoursAndMinutes, type SaveSlot } from "./persona-5-royal-data";
import type { Game } from "./persona-5-royal-game";
import {
  drawGlyphs,
  glyphsWidth,
  lostDigit,
  readGlyphs,
  stampOf,
} from "./persona-5-royal-ink";
import type { PageShape } from "./persona-5-royal-names";

export const SAVE_SLOTS = 16;
export const STAGE_W = 1920;
export const SAVES_RED = "#e60f12";
export const SAVES_WHITE = "#ebebeb";

const INK = "#0f0f0f";
const HAT_GRAY = "#bdbdbd";
const EMPTY_INK = "#4b4b4b";
const EMPTY_INK_OPEN = "rgba(20, 0, 0, 0.62)";
const PAGE_COLORS = {
  used: { idle: [235, 235, 235], lit: [255, 255, 255] },
  empty: { idle: [160, 160, 160], lit: [180, 180, 180] },
} as const;
const OPEN_COLOR = [230, 15, 18] as const;
const ART_SCALE = 0.42;
const HAT_SCALE = 0.34;
const TEXT_ROOM = 460;
const HALF = 0.5;
const TRANSLATED_WEEKDAY_ZOOM = 0.39;
const FIRST_PAGE = -2;
const LAST_PAGE = 7;
const DRAWN_BEFORE = 1.9;
const DRAWN_AFTER = 6.5;
const FADE_SPEED = 1.6;
const LEAVE_SPEED = 1.4;
const HOLES_SHIFT = [150, 190] as const;
const PAGE_EDGE_FROM = 1900;
const LOCATION_FONT = 46;
const TAB_FONT = 45;
const NAME_FONT = 42;
const OPEN_DATE = { month: [565, 498], day: [728, 487], step: 95, rise: 6.6 };
const OPEN_TIME = { left: 42, top: 27, rise: 0.044 };
const OPEN_CLOCK = { at: [1436, 398], step: 36.4, rise: 10.6 };
const OPEN_LEVEL = { at: [1714, 240], step: 43, rise: 12 };
const TAB_DATE = { month: -33, day: 30, step: 36, weekdayGap: 53 };
const TAB_TIME = { zoom: 0.4, gap: 32 };
const TAB_LEVEL = { left: 815, step: 35 };
const BEHIND_ORDER_SHARE = 0.01;
const DEGREE = Math.PI / 180;
const FONT_SETS = ["g"];
const PHONE_MOVES: Readonly<Record<string, readonly [number, number]>> = {
  place: [-306, 2],
  level: [-640, 186],
};
const PHONE_HIDDEN = new Set(["phone", "name", "tab-place", "tab-level"]);

export interface PagesView {
  game: Game;
  slots: ReadonlyMap<number, SaveSlot>;
  position: number;
  hovered: number | null;
  width: number;
  offset: number;
  isPhone: boolean;
}

interface Mark {
  id?: string;
  text?: string;
  x: number;
  y: number;
  turn: number;
  w: number;
  h: number;
  color: string;
  role: string;
}

interface MarkOptions {
  zoom?: number;
  part?: string;
  role?: string;
}

const mix = (from: number, to: number, share: number) =>
  from + (to - from) * share;

class MarkSheet {
  readonly marks: Mark[] = [];

  constructor(
    private readonly game: Game,
    private readonly isPhone: boolean
  ) {}

  private place(part: string | undefined, x: number, y: number) {
    if (!this.isPhone || !part) return [x, y] as const;
    if (PHONE_HIDDEN.has(part)) return null;
    const [moveX, moveY] = PHONE_MOVES[part] ?? [0, 0];
    return [x + moveX, y + moveY] as const;
  }

  widthOf(id: string, zoom = HALF) {
    return ((this.game.sprite(id)?.[3] ?? 0) / ART_SCALE) * zoom;
  }

  art(
    id: string,
    x: number,
    y: number,
    turn: number,
    color: string,
    { zoom = HALF, part, role = "" }: MarkOptions = {}
  ) {
    const rect = this.game.sprite(id);
    const at = this.place(part, x, y);
    if (!rect || !at) return;
    const scale = zoom / (id === "sHat" ? HAT_SCALE : ART_SCALE);
    this.marks.push({
      id,
      x: at[0],
      y: at[1],
      turn,
      w: rect[3] * scale,
      h: rect[4] * scale,
      color,
      role,
    });
  }

  rightAligned(
    id: string,
    base: string,
    [x, y, turn]: readonly [number, number, number],
    color: string,
    options: MarkOptions
  ) {
    const extra = (this.widthOf(id) - this.widthOf(base)) / 2;
    const angle = turn * DEGREE;
    this.art(
      id,
      x - extra * Math.cos(angle),
      y - extra * Math.sin(angle),
      turn,
      color,
      options
    );
  }

  text(
    text: string,
    [x, y, turn]: readonly [number, number, number],
    h: number,
    color: string,
    part: string,
    role: string
  ) {
    const at = this.place(part, x, y);
    if (!at || !text) return;
    this.marks.push({ text, x: at[0], y: at[1], turn, w: 0, h, color, role });
  }
}

const digitsOf = (value: number) => Array.from(String(value));

function openPageMarks(
  { game, isPhone }: PagesView,
  slot: SaveSlot | undefined,
  index: number,
  isLit: boolean
): Mark[] {
  const sheet = new MarkSheet(game, isPhone);
  const number = () =>
    sheet.art(`sN:${index + 1}`, 488, 694, -1, INK, { role: "number" });
  if (!slot?.date) {
    sheet.art("sNone", 1010, 455, -15, isLit ? EMPTY_INK_OPEN : EMPTY_INK, {
      zoom: 0.95,
      role: "none",
    });
    number();
    return sheet.marks;
  }
  const { month, day, weekday, time } = slot.date;
  const ink = isLit ? "#ffffff" : SAVES_RED;
  if (slot.newGamePlus) {
    const color = isLit ? "rgba(0, 0, 0, 0.3)" : HAT_GRAY;
    sheet.art("sHat", 545, 452, -14, color, { zoom: 0.42, role: "hat" });
  }
  let order = 0;
  const dateDigit = (id: string, x: number, y: number) => {
    sheet.art(id, x, y, -4, ink, { role: `date${order}` });
    order += 1;
  };
  digitsOf(month)
    .reverse()
    .forEach((digit, place) =>
      dateDigit(
        `sD:${digit}`,
        OPEN_DATE.month[0] - OPEN_DATE.step * place,
        OPEN_DATE.month[1] + OPEN_DATE.rise * place
      )
    );
  dateDigit("sD:s", 648, 492);
  const days = digitsOf(day);
  days.forEach((digit, place) =>
    dateDigit(
      `sD:${digit}`,
      OPEN_DATE.day[0] + OPEN_DATE.step * place,
      OPEN_DATE.day[1] - OPEN_DATE.rise * place
    )
  );
  const [tagX, tagY] = days.length > 1 ? [908, 492] : [804, 498];
  sheet.art(`sp:${weekday}`, tagX, tagY, 0, ink, { role: "weekday" });
  sheet.art(`sw:${weekday}`, tagX, tagY, 0, isLit ? SAVES_RED : SAVES_WHITE, {
    zoom: game.isTranslated ? TRANSLATED_WEEKDAY_ZOOM : HALF,
    role: "weekday-name",
  });
  if (time) {
    const timeW = sheet.widthOf(`sT:${time}`);
    sheet.art(
      `sT:${time}`,
      tagX + OPEN_TIME.left + timeW / 2,
      tagY + OPEN_TIME.top - timeW * OPEN_TIME.rise,
      -5,
      ink,
      { role: "time" }
    );
  }
  sheet.text(
    game.name(slot.location),
    [1307, 355, -14.5],
    LOCATION_FONT,
    ink,
    "place",
    "place"
  );
  sheet.art("sPT", 1152, 486, -16, INK, { part: "phone" });
  const { hours, minutes } = hoursAndMinutes(slot.seconds);
  Array.from(`${hours}:${minutes}`)
    .reverse()
    .forEach((char, place) =>
      sheet.art(
        `sm:${char === ":" ? "c" : char}`,
        OPEN_CLOCK.at[0] - OPEN_CLOCK.step * place,
        OPEN_CLOCK.at[1] + OPEN_CLOCK.rise * place,
        -16,
        INK,
        { part: "phone" }
      )
    );
  sheet.rightAligned("sLv", "sLv", [1658, 270, -16], ink, {
    part: "level",
    role: "level",
  });
  digitsOf(slot.level).forEach((digit, place) =>
    sheet.art(
      `sd:${digit}`,
      OPEN_LEVEL.at[0] + OPEN_LEVEL.step * place,
      OPEN_LEVEL.at[1] - OPEN_LEVEL.rise * place,
      -16,
      ink,
      {
        part: "level",
        role: `level${place}`,
      }
    )
  );
  sheet.text(slot.name, [1700, 314, -14.5], NAME_FONT, INK, "name", "");
  if (slot.difficulty) sheet.art(`sB:${slot.difficulty}`, 688, 638, -1, INK);
  if (slot.newGamePlus) sheet.art("s*", 397, 679, -2, INK, { role: "star" });
  number();
  return sheet.marks;
}

function tabMarks(
  { game, isPhone }: PagesView,
  slot: SaveSlot | undefined,
  index: number
): Mark[] {
  const sheet = new MarkSheet(game, isPhone);
  const number = () =>
    sheet.art(`sN:${index + 1}`, -196, 27, 16, INK, {
      zoom: 0.4,
      role: "number",
    });
  if (!slot?.date) {
    sheet.art("sNone", 338, 2, 0, EMPTY_INK, { role: "none" });
    number();
    return sheet.marks;
  }
  const { month, day, weekday, time } = slot.date;
  if (slot.newGamePlus) {
    sheet.art("sHat", -86, -6, 8, HAT_GRAY, { zoom: 0.165, role: "hat" });
  }
  let order = 0;
  const dateDigit = (id: string, x: number) => {
    sheet.art(id, x, 0, 0, SAVES_RED, { role: `date${order}` });
    order += 1;
  };
  digitsOf(month)
    .reverse()
    .forEach((digit, place) =>
      dateDigit(`sd:${digit}`, TAB_DATE.month - TAB_DATE.step * place)
    );
  dateDigit("sd:s", 0);
  const days = digitsOf(day);
  days.forEach((digit, place) =>
    dateDigit(`sd:${digit}`, TAB_DATE.day + TAB_DATE.step * place)
  );
  const tagX =
    TAB_DATE.day + TAB_DATE.step * (days.length - 1) + TAB_DATE.weekdayGap;
  sheet.art(`st:${weekday}`, tagX, 0, 0, SAVES_RED, { role: "weekday" });
  if (time) {
    const { zoom, gap } = TAB_TIME;
    const timeW = sheet.widthOf(`sT:${time}`, zoom);
    sheet.art(`sT:${time}`, tagX + gap + timeW / 2, 7, 0, SAVES_RED, {
      zoom,
      role: "time",
    });
  }
  sheet.text(
    game.name(slot.location),
    [497, 8, 0],
    TAB_FONT,
    INK,
    "tab-place",
    "place"
  );
  sheet.rightAligned("slv", "slv", [776, 13, 0], INK, {
    part: "tab-level",
    role: "level",
  });
  digitsOf(slot.level).forEach((digit, place) =>
    sheet.art(
      `sm:${digit}`,
      TAB_LEVEL.left + TAB_LEVEL.step * place,
      4,
      0,
      INK,
      {
        zoom: 0.56,
        part: "tab-level",
        role: `level${place}`,
      }
    )
  );
  if (slot.newGamePlus) {
    sheet.art("s*", -252, -9, 16, INK, { zoom: ART_SCALE, role: "star" });
  }
  number();
  return sheet.marks;
}

interface Place {
  x: number;
  y: number;
  turn: number;
  zoom: number;
}

function drawMark(
  context: CanvasRenderingContext2D,
  game: Game,
  mark: Mark,
  place?: Place
) {
  const { x, y, turn, zoom } = place ?? { ...mark, zoom: 1 };
  const h = mark.h * zoom;
  context.save();
  context.translate(x, y);
  context.rotate(turn * DEGREE);
  if (mark.text) {
    const glyphs = readGlyphs(game, mark.text, h, FONT_SETS);
    const width = glyphsWidth(glyphs);
    context.scale(Math.min(1, TEXT_ROOM / Math.max(width, 1)), 1);
    drawGlyphs(context, game, glyphs, {
      x: -width / 2,
      top: -h / 2,
      h,
      color: mark.color,
    });
  } else if (mark.id) {
    const stamp = stampOf(game, mark.id, mark.color);
    const w = mark.w * zoom;
    const digit = lostDigit(game, mark.id);
    if (stamp) context.drawImage(stamp, -w / 2, -h / 2, w, h);
    else if (digit) {
      context.fillStyle = mark.color;
      context.font = `700 ${h}px sans-serif`;
      context.textAlign = "center";
      context.textBaseline = "middle";
      context.fillText(digit, 0, 0, w);
    }
  }
  context.restore();
}

function drawTurningPage(
  context: CanvasRenderingContext2D,
  view: PagesView,
  index: number,
  share: number,
  tabAt: readonly number[],
  fade: number
) {
  const { game, slots } = view;
  const slot = slots.get(index);
  const open = openPageMarks(view, slot, index, true);
  const tab = tabMarks(view, slot, index);
  const [tabX, tabY, tabTurn] = tabAt;
  const cos = Math.cos(tabTurn * DEGREE);
  const sin = Math.sin(tabTurn * DEGREE);
  const alpha = context.globalAlpha;
  const weekday = open.find(({ role }) => role === "weekday");
  open.forEach((mark) => {
    const isWeekdayName = mark.role === "weekday-name";
    const role = isWeekdayName ? "weekday" : mark.role;
    const goal = role ? tab.find((item) => item.role === role) : undefined;
    if (!goal) {
      if (fade <= 0) return;
      context.globalAlpha = alpha * fade;
      drawMark(context, game, mark);
      context.globalAlpha = alpha;
      return;
    }
    const isEarly = share < HALF;
    if (!isEarly && isWeekdayName) return;
    const from = isWeekdayName && weekday ? weekday : mark;
    const drawn = isEarly ? from : goal;
    drawMark(context, game, isEarly ? mark : goal, {
      x: mix(mark.x, tabX + goal.x * cos - goal.y * sin, share),
      y: mix(mark.y, tabY + goal.x * sin + goal.y * cos, share),
      turn: mix(mark.turn, goal.turn + tabTurn, share),
      zoom: mix(from.h, goal.h, share) / drawn.h,
    });
  });
}

const crossing = (
  [ax, ay, bx, by]: readonly number[],
  [cx, cy, dx, dy]: readonly number[]
) => {
  const slopeA = (by - ay) / (bx - ax);
  const slopeB = (dy - cy) / (dx - cx);
  return (cy - ay + slopeA * ax - slopeB * cx) / (slopeA - slopeB);
};

const along = ([ax, ay, bx, by]: readonly number[], x: number) =>
  ay + ((by - ay) * (x - ax)) / (bx - ax);

function reachEdge(outline: readonly number[], right: number): number[] {
  const [startX, startY, topX, topY, bottomX, bottomY, endX, endY, ...rest] =
    outline;
  if (topX < PAGE_EDGE_FROM || right <= topX) return [...outline];
  const top = [startX, startY, topX, topY];
  const bottom = [endX, endY, bottomX, bottomY];
  const meet = crossing(top, bottom);
  const edge = meet > topX ? Math.min(right, meet) : right;
  return [
    startX,
    startY,
    edge,
    along(top, edge),
    edge,
    along(bottom, edge),
    endX,
    endY,
    ...rest,
  ];
}

function pageAt(
  pages: Readonly<Record<string, PageShape>>,
  distance: number,
  right: number
): PageShape | null {
  const place = Math.max(FIRST_PAGE, Math.min(LAST_PAGE, distance));
  const index = Math.floor(place);
  const from = pages[index];
  const to = pages[Math.min(LAST_PAGE, index + 1)];
  if (!from || !to) return null;
  const blend = (part: 0 | 1) =>
    from[part].map((value, at) => mix(value, to[part][at], place - index));
  return [reachEdge(blend(0), right), blend(1)];
}

function drawOrder(position: number): number[] {
  const rank = (index: number) => {
    const distance = index - position;
    return distance < -HALF ? distance * BEHIND_ORDER_SHARE - 1 : distance;
  };
  return Array.from({ length: SAVE_SLOTS }, (_, index) => index)
    .filter((index) => {
      const distance = index - position;
      return distance > -DRAWN_BEFORE && distance < DRAWN_AFTER;
    })
    .sort((a, b) => rank(b) - rank(a));
}

const tracePage = (
  context: CanvasRenderingContext2D,
  outline: readonly number[]
) => {
  context.beginPath();
  for (let index = 0; index < outline.length; index += 2) {
    context.lineTo(outline[index], outline[index + 1]);
  }
  context.closePath();
};

export function drawPages(context: CanvasRenderingContext2D, view: PagesView) {
  const { game, slots, position, hovered, width, offset } = view;
  const { pages, holes } = game.names.shapes;
  const holesPath = new Path2D(holes);
  drawOrder(position).forEach((index) => {
    const distance = index - position;
    const page = pageAt(pages, distance, width - offset);
    if (!page) return;
    const [outline, tabAt] = page;
    const slot = slots.get(index);
    const colors = PAGE_COLORS[slot ? "used" : "empty"];
    const color = colors[index === hovered ? "lit" : "idle"];
    const share = Math.min(1, Math.abs(distance));
    context.save();
    context.globalAlpha =
      distance < -1 ? Math.max(0, 1 - (-1 - distance) * LEAVE_SPEED) : 1;
    tracePage(context, outline);
    context.fillStyle = `rgb(${color
      .map((value, at) => Math.round(mix(OPEN_COLOR[at], value, share)))
      .join(", ")})`;
    context.fill();
    context.clip();
    if (share === 1) {
      context.translate(tabAt[0], tabAt[1]);
      context.rotate(tabAt[2] * DEGREE);
      tabMarks(view, slot, index).forEach((mark) =>
        drawMark(context, game, mark)
      );
    } else {
      const fade = Math.max(0, 1 - share * FADE_SPEED);
      if (share > 0) {
        const goal = pages[distance < 0 ? -1 : 1]?.[1] ?? tabAt;
        drawTurningPage(context, view, index, share, goal, fade);
      } else {
        openPageMarks(view, slot, index, true).forEach((mark) =>
          drawMark(context, game, mark)
        );
      }
      context.globalAlpha *= fade;
      context.translate(distance * HOLES_SHIFT[0], distance * HOLES_SHIFT[1]);
      context.fillStyle = INK;
      context.fill(holesPath);
    }
    context.restore();
  });
}

export function pageUnder(
  context: CanvasRenderingContext2D,
  { game, position, width, offset }: PagesView,
  x: number,
  y: number
): number | null {
  context.save();
  context.setTransform(1, 0, 0, 1, 0, 0);
  const found = drawOrder(position)
    .reverse()
    .find((index) => {
      const page = pageAt(
        game.names.shapes.pages,
        index - position,
        width - offset
      );
      if (!page) return false;
      tracePage(context, page[0]);
      return context.isPointInPath(x, y);
    });
  context.restore();
  return found ?? null;
}
