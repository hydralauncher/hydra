const DIGIT_EM = 0.55;
const NARROW_EM: Readonly<Record<string, number>> = {
  "1": 0.36,
  ",": 0.23,
  ".": 0.23,
  ":": 0.23,
  " ": 0.25,
  "\u00a0": 0.25,
  I: 0.36,
  l: 0.23,
  i: 0.23,
};
const WIDE_EM: Readonly<Record<string, number>> = {
  "%": 0.76,
  m: 0.75,
  w: 0.75,
  M: 0.7,
  W: 0.8,
};
const SMALL_EM = 0.5;
const CAPITAL_EM = 0.58;
const SNAPPED_SCALES = [3, 2, 1.75, 1.5, 1.25, 1];

const charEm = (char: string) => {
  const known = NARROW_EM[char] ?? WIDE_EM[char];
  if (known) return known;
  if (char >= "0" && char <= "9") return DIGIT_EM;
  return char === char.toLowerCase() ? SMALL_EM : CAPITAL_EM;
};

/** Width of a text in the game's font, in em. */
const textEm = (text: string) =>
  Array.from(text).reduce((sum, char) => sum + charEm(char), 0);

/** The largest font size, up to `max`, that keeps the text on one line. */
export const fitFont = (text: string, width: number, max: number) =>
  Math.min(max, Math.floor(width / Math.max(textEm(text), 0.1)));

/** The same for a text that may wrap: its shortest split into two lines. */
export function fitWrapped(text: string, width: number, max: number) {
  const words = text.split(" ");
  const splits = words.map((_, index) =>
    Math.max(
      textEm(words.slice(0, index).join(" ")),
      textEm(words.slice(index).join(" "))
    )
  );
  return Math.min(max, Math.floor(width / Math.max(Math.min(...splits), 0.1)));
}

/** Pixel art stays even at these scales; below 1 it has to shrink freely. */
export const snapScale = (scale: number) =>
  SNAPPED_SCALES.find((step) => scale >= step) ?? scale;

export interface CellGrid {
  columns: number;
  scale: number;
}

/** The columns that give `count` equal cells their largest scale in a box. */
export function fitGrid(
  count: number,
  cell: { w: number; h: number },
  gap: { x: number; y: number },
  area: { w: number; h: number }
): CellGrid {
  let best: CellGrid = { columns: 1, scale: 0 };
  for (let columns = 1; columns <= count; columns++) {
    const rows = Math.ceil(count / columns);
    const scale = Math.min(
      (area.w - gap.x * (columns - 1)) / columns / cell.w,
      (area.h - gap.y * (rows - 1)) / rows / cell.h
    );
    if (scale > best.scale) best = { columns, scale };
  }
  return { ...best, scale: snapScale(best.scale) };
}
