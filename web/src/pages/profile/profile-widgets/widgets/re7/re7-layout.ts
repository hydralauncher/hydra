const MIN_FONT_PX = 8;
const FONT_STEP_PX = 0.5;
const DIGIT_EM = 0.56;
const SMALL_EM = 0.48;
const CAPITAL_EM = 0.6;
const CHAR_EM: Readonly<Record<string, number>> = {
  " ": 0.28,
  ".": 0.28,
  ",": 0.28,
  ":": 0.28,
  "-": 0.32,
  I: 0.23,
  L: 0.37,
  J: 0.35,
  T: 0.44,
  A: 0.68,
  Ã: 0.68,
  C: 0.64,
  Ç: 0.64,
  D: 0.64,
  G: 0.76,
  H: 0.66,
  M: 0.83,
  N: 0.76,
  O: 0.8,
  Ó: 0.8,
  Õ: 0.8,
  Q: 0.8,
  U: 0.65,
  W: 1,
  i: 0.25,
  l: 0.22,
  t: 0.23,
  f: 0.27,
  r: 0.34,
  m: 0.75,
  w: 0.7,
};

const charEm = (char: string) => {
  const known = CHAR_EM[char];
  if (known) return known;
  if (char >= "0" && char <= "9") return DIGIT_EM;
  return char === char.toLowerCase() ? SMALL_EM : CAPITAL_EM;
};

/** Width of a text in the game's label font, in em. */
export const textEm = (text: string, spacing = 0) =>
  Array.from(text).reduce((sum, char) => sum + charEm(char) + spacing, 0);

/** The largest font size, up to `max`, that keeps the text on one line. */
export const fitFont = (
  text: string,
  width: number,
  max: number,
  spacing = 0
) => Math.min(max, Math.floor(width / Math.max(textEm(text, spacing), 0.1)));

const lineCount = (words: readonly number[], space: number, width: number) => {
  let lines = 1;
  let used = 0;
  for (const word of words) {
    if (used && used + space + word > width) {
      lines += 1;
      used = word;
    } else {
      used += used ? space + word : word;
    }
  }
  return lines;
};

/** The largest font size, up to `max`, that wraps the text in `lines`. */
export function fitLines(
  text: string,
  width: number,
  max: number,
  lines: number,
  spacing = 0
): number {
  const words = text.split(" ").map((word) => textEm(word, spacing));
  const space = textEm(" ", spacing);
  const longest = Math.max(...words);
  for (let size = max; size > MIN_FONT_PX; size -= FONT_STEP_PX) {
    const room = width / size;
    if (longest <= room && lineCount(words, space, room) <= lines) return size;
  }
  return MIN_FONT_PX;
}

export interface Re7Box {
  w: number;
  h: number;
}

export interface LayoutBox extends Re7Box {
  /** The size of the smallest text on the card. */
  text: number;
  /** The card lays itself out in all the room there is. */
  isFluid?: boolean;
  /** Only for when no other layout can be read. */
  isLastResort?: boolean;
}

const MIN_LEGIBLE_PX = 10.5;
const MAX_SCALE = 1.6;

/** The layout that fills the most of a card with text that can be read. */
export function pickLayout<L extends LayoutBox>(
  layouts: readonly L[],
  { w, h }: Re7Box
): { layout: L; scale: number } {
  const options = layouts.map((layout) => {
    const scale = Math.min(w / layout.w, h / layout.h, MAX_SCALE);
    const fill = layout.isFluid
      ? Math.min(scale, 1)
      : (layout.w * layout.h * scale * scale) / (w * h);
    return { layout, scale, fill, textPx: layout.text * scale };
  });
  const legible = options.filter(
    ({ layout, textPx }) => textPx >= MIN_LEGIBLE_PX && !layout.isLastResort
  );
  if (!legible.length) {
    return options.reduce(
      (best, next) => (next.textPx > best.textPx ? next : best),
      options[0]
    );
  }
  return legible.reduce(
    (best, next) => (next.fill > best.fill ? next : best),
    legible[0]
  );
}

export interface Thing {
  id: string;
  w: number;
  h: number;
}

export interface Spot {
  id: string;
  x: number;
  y: number;
}

interface Area {
  w: number;
  h: number;
  /** The corner at the bottom left that the figure needs. */
  corner: { w: number; h: number };
}

const PACK_STEP = 0.02;
const MIN_PACK_SCALE = 0.1;

function packAt(things: readonly Thing[], area: Area, gap: number, k: number) {
  const spots: Spot[] = [];
  let rest = [...things];
  let top = 0;
  while (rest.length) {
    const height = rest[0].h * k;
    const isBeside = top + height > area.h - area.corner.h;
    const left = isBeside ? area.corner.w : 0;
    const width = area.w - left;
    const row: Thing[] = [];
    let used = 0;
    for (const thing of rest) {
      if (used + thing.w * k + gap * row.length > width) continue;
      row.push(thing);
      used += thing.w * k;
    }
    if (!row.length) return null;
    const rowHeight = Math.max(...row.map((thing) => thing.h * k));
    if (top + rowHeight > area.h) return null;
    const space = (width - used) / (row.length + 1);
    let x = left + space;
    for (const thing of row) {
      spots.push({
        id: thing.id,
        x: x + (thing.w * k) / 2,
        y: top + rowHeight / 2,
      });
      x += thing.w * k + space;
    }
    rest = rest.filter((thing) => !row.includes(thing));
    top += rowHeight + gap;
  }
  const isBeside = top - gap > area.h - area.corner.h;
  const limit = isBeside ? area.h : area.h - area.corner.h;
  const shift = (limit - (top - gap)) / 2;
  return spots.map((spot) => ({ ...spot, y: spot.y + shift }));
}

/** Lays things out in rows, as large as they fit around the figure. */
export function packThings(
  things: readonly Thing[],
  area: Area,
  gap: number,
  maxScale: number
): { spots: Spot[]; scale: number } {
  for (let scale = maxScale; scale > MIN_PACK_SCALE; scale -= PACK_STEP) {
    const spots = packAt(things, area, gap, scale);
    if (spots) return { spots, scale };
  }
  return { spots: [], scale: MIN_PACK_SCALE };
}

/** The columns that give `count` cells their largest scale in a box. */
export function fitGrid(
  count: number,
  cell: { w: number; h: number },
  area: { w: number; h: number },
  maxScale: number
) {
  let best = { columns: 1, rows: count, scale: 0 };
  for (let columns = 1; columns <= count; columns++) {
    const rows = Math.ceil(count / columns);
    const scale = Math.min(
      area.w / columns / cell.w,
      area.h / rows / cell.h,
      maxScale
    );
    if (scale > best.scale) best = { columns, rows, scale };
  }
  return best;
}
