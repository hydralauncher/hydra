export type SizeKey = "1x1" | "2x1" | "2x2" | "3x1" | "3x2" | "4x1" | "4x2";

export const SIZE_KEYS: readonly SizeKey[] = [
  "1x1",
  "2x1",
  "2x2",
  "3x1",
  "3x2",
  "4x1",
  "4x2",
];

const ROW_HEIGHT = 168;
const TWO_ROWS_HEIGHT = 352;

export const isTall = (z: SizeKey) => z.endsWith("x2");

export const designHeight = (z: SizeKey) =>
  isTall(z) ? TWO_ROWS_HEIGHT : ROW_HEIGHT;

export const isWide = (width: number) => width >= 500;

const SPREAD_ART_WIDTH = 718;
const SPREAD_WIDTH = 722;
const PAGE_WIDTH = 362;
const BOOK_HEIGHT = 346;
const BOOK_MARGIN = 14;
const PAPER_BLEED = 10;
const MIN_SPREAD_SCALE = 0.857;
const MIN_PAGE_SCALE = 0.871;

export interface Desk {
  spread: boolean;
  k: number;
  width: number;
}

export const bookBox = ({ k, width }: Desk) => ({
  w: width / k - BOOK_MARGIN,
  h: BOOK_HEIGHT / k - PAPER_BLEED,
});

export const spreadDesk = (width: number): Desk => ({
  spread: true,
  k: Math.max(MIN_SPREAD_SCALE, width / SPREAD_WIDTH),
  width,
});

export const pageDesk = (width: number): Desk => ({
  spread: false,
  k: Math.max(MIN_PAGE_SCALE, width / PAGE_WIDTH),
  width,
});

const fixedSpread = (k: number): Desk => ({
  spread: true,
  k,
  width: SPREAD_WIDTH * k,
});

const READING_NOTE_WIDTH = 170;
const MIN_READING_SCALE = 0.88;

export function readingDesk(width: number): Desk {
  if (width >= 880) return fixedSpread(1);
  if (width >= 780) {
    const k = (width - READING_NOTE_WIDTH) / SPREAD_WIDTH;
    return fixedSpread(Math.max(MIN_READING_SCALE, k));
  }
  if (width >= 487) return { spread: false, k: 1, width: PAGE_WIDTH };
  if (width >= 400) return { spread: false, k: MIN_PAGE_SCALE, width: 315 };
  return pageDesk(width);
}

export function choicesDesk(width: number): Desk {
  if (width >= 1000) return fixedSpread(1);
  if (width >= 780) return fixedSpread(0.89);
  return spreadDesk(width);
}

export function paperOffset(desk: Desk, side?: number) {
  const paper = bookBox(desk).w + PAPER_BLEED;
  if (side === 0) return 0;
  if (side === 1) return SPREAD_ART_WIDTH - 1 - paper;
  return Math.max(0, (SPREAD_ART_WIDTH - paper) / 2);
}

export const noteWidth = (width: number, desk: Desk) => width - desk.width;

export const MIN_NOTE_WIDTH = 80;
export const NARROW_NOTE_WIDTH = 185;
export const THIN_NOTE_WIDTH = 120;
