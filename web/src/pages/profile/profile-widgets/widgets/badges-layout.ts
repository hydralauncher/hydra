export type BadgesMode = "one" | "row" | "grid";

export interface BadgesLayout {
  mode: BadgesMode;
  size: number;
  slots: number;
  columns: number;
}

const HEAD = 30;
const PAD = 32;

export function fitBadges(
  width: number,
  height: number,
  span: { w: number; h: number },
): BadgesLayout {
  const innerWidth = width - PAD;
  const innerHeight = height - PAD - HEAD;

  if (span.w === 1 && span.h === 1) {
    return {
      mode: "one",
      size: Math.max(0, Math.min(height - PAD - 24, innerWidth)),
      slots: 1,
      columns: 1,
    };
  }

  if (span.h >= 2) {
    const columns = Math.max(1, Math.floor((innerWidth + 8) / 104));
    const rows = Math.max(1, Math.floor((innerHeight + 8) / 114));
    const size = Math.max(
      64,
      Math.min(
        80,
        Math.floor((innerHeight + 8) / rows - 50),
        Math.floor((innerWidth + 8) / columns - 16),
      ),
    );
    return { mode: "grid", size, slots: columns * rows, columns };
  }

  const size = Math.min(innerHeight, 96);
  return {
    mode: "row",
    size,
    slots: Math.max(1, Math.floor((innerWidth + 12) / (size + 12))),
    columns: 1,
  };
}

const jitter = (index: number, salt: number) => {
  const value = Math.sin(index * 12.9898 + salt * 78.233) * 43758.5453;
  return value - Math.floor(value);
};

export interface PileSpot {
  left: number;
  top: number;
  size: number;
  layer: number;
  turn: number;
}

export function pileSpots(count: number): PileSpot[] {
  const columns = Math.max(1, Math.ceil(Math.sqrt(count)));
  const rows = Math.max(1, Math.ceil(count / columns));
  const size = count <= 2 ? 60 : count <= 4 ? 54 : count <= 9 ? 48 : 40;
  const room = 100 - size;
  const clamp = (value: number) => Math.max(0, Math.min(room, value));

  return Array.from({ length: count }, (_, index) => {
    const column = index % columns;
    const row = Math.floor(index / columns);
    return {
      left: clamp(
        (columns > 1 ? column / (columns - 1) : 0.5) * room +
          (jitter(index, 1) - 0.5) * 34,
      ),
      top: clamp(
        (rows > 1 ? row / (rows - 1) : 0.5) * room +
          (jitter(index, 2) - 0.5) * 34,
      ),
      size,
      layer: 1 + Math.round(jitter(index, 3) * 9),
      turn: Math.round((jitter(index, 4) - 0.5) * 50),
    };
  });
}
