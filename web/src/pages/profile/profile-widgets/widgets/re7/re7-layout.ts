/** From this width on, a card has room for a second column. */
export const TWO_COLUMN_MIN_PX = 640;
/** Letter spacing for labels in a narrow space, in em. */
export const TIGHT_SPACING = 0.05;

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
