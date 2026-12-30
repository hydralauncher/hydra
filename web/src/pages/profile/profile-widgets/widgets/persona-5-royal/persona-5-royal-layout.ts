const NARROW_BELOW_PX = 440;
const WIDE_FROM_PX = 640;

export type CardWidth = "narrow" | "medium" | "wide";

export const cardWidth = (width: number): CardWidth => {
  if (width < NARROW_BELOW_PX) return "narrow";
  return width < WIDE_FROM_PX ? "medium" : "wide";
};
