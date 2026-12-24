import { createTextFit } from "../slot-game/text-fit";
import { fitCells, type CellGrid } from "../slot-game/cell-grid";

const { fitFont, fitWrapped } = createTextFit({
  digit: 0.55,
  small: 0.5,
  capital: 0.58,
  chars: {
    "1": 0.36,
    ",": 0.23,
    ".": 0.23,
    ":": 0.23,
    " ": 0.25,
    "\u00a0": 0.25,
    I: 0.36,
    l: 0.23,
    i: 0.23,
    "%": 0.76,
    m: 0.75,
    w: 0.75,
    M: 0.7,
    W: 0.8,
  },
});
export { fitFont, fitWrapped };

const SNAPPED_SCALES = [3, 2, 1.75, 1.5, 1.25, 1];

/** Pixel art stays even at these scales; below 1 it has to shrink freely. */
export const snapScale = (scale: number) =>
  SNAPPED_SCALES.find((step) => scale >= step) ?? scale;

/** `fitCells` for pixel art. */
export function fitGrid(...grid: Parameters<typeof fitCells>): CellGrid {
  const best = fitCells(...grid);
  return { ...best, scale: snapScale(best.scale) };
}
