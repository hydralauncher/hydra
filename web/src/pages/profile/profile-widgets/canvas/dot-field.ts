/** The size of a dot and the distance between two dots, in pixels. */
export const DOT_SIZE = 3;
export const DOT_STEP = 18;

/** How brightly the dot at this place of the field is lit, 0 to 1. */
export type DotLight = (x: number, y: number) => number;

/** The dots behind the widgets. */
export interface DotField {
  /** Where the field is in the window now, and its first dot inside it. */
  place: () => { left: number; top: number; x0: number; y0: number };
  /** Draws the dots again under this light, or at rest without one. */
  light: (glow: DotLight | null) => void;
}
