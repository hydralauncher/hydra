const GAP = 16;
const EDGE = 16;
const MIN_SPACE = 8;
const ARROW_HALF = 6;
const ARROW_OUT = 7;
const ARROW_START = 14;
const ARROW_END = 26;

export interface TourRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

interface Size {
  w: number;
  h: number;
}

export interface CardPlace {
  x: number;
  y: number;
  arrowX: number;
  arrowY: number;
  arrowTurn: number;
}

const clamp = (value: number, min: number, max: number) =>
  Math.max(min, Math.min(max, value));

export function placeCard(ring: TourRect, card: Size, area: Size): CardPlace {
  const isUnder = ring.y + ring.h + GAP + card.h < area.h - MIN_SPACE;
  const isAbove = ring.y - GAP - card.h > MIN_SPACE;
  const middleX = ring.x + ring.w / 2;
  const middleY = ring.y + ring.h / 2;

  if (isUnder || isAbove) {
    const x = clamp(middleX - card.w / 2, EDGE, area.w - card.w - EDGE);
    return {
      x,
      y: isUnder ? ring.y + ring.h + GAP : ring.y - GAP - card.h,
      arrowX: clamp(middleX - x - ARROW_HALF, ARROW_START, card.w - ARROW_END),
      arrowY: isUnder ? -ARROW_OUT : card.h - ARROW_OUT,
      arrowTurn: isUnder ? 45 : 225,
    };
  }

  const isRight = ring.x + ring.w + GAP + card.w < area.w - MIN_SPACE;
  const y = clamp(middleY - card.h / 2, EDGE, area.h - card.h - EDGE);
  return {
    x: isRight ? ring.x + ring.w + GAP : Math.max(EDGE, ring.x - GAP - card.w),
    y,
    arrowX: isRight ? -ARROW_OUT : card.w - ARROW_OUT,
    arrowY: clamp(middleY - y - ARROW_HALF, ARROW_START, card.h - ARROW_END),
    arrowTurn: isRight ? -45 : 135,
  };
}
