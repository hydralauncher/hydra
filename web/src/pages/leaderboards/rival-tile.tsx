import { useMemo } from "react";

import { PIXEL_ICONS } from "@renderer/components/gamification/gamification-art";
import { BAYER_4X4 } from "@renderer/components/gamification/gamification-colors";
import { FLAME_STAGE_ART } from "@renderer/components/gamification/gamification-icons";
import { PixelArt } from "@renderer/components/gamification/pixel-art";
import { getStreakStageIndex } from "@renderer/components/gamification/streak-stages";

// The tile is a 22-cell grid drawn at two pixels a cell.
const TILE_CELLS = 22;
export const RIVAL_TILE_SIZE = 44;
const INK_COLOR = "#f0f1f7";
const SHADOW_COLOR = "#0d0d0d";
const DEFAULT_GLOW = "#6a8cff";
const GLOW_OPACITY = 0.6;
// The glow rises from the bottom: no cells above this row, most of them at
// the last one.
const GLOW_FIRST_ROW = 7;
const GLOW_DENSITY = 0.9;
const BAYER_LEVELS = 16;
const STREAK_METRIC = "streak";

const METRIC_ART: Partial<
  Record<string, { rows: readonly string[]; glow: string }>
> = {
  playtime: { rows: PIXEL_ICONS.clock, glow: "#16b2d6" },
  games: { rows: PIXEL_ICONS.pad, glow: DEFAULT_GLOW },
  achievements: { rows: PIXEL_ICONS.cup, glow: "#b05cff" },
};

const toGlow = (hex: string) => {
  const channel = (start: number) =>
    Number.parseInt(hex.slice(start, start + 2), 16);
  return `rgba(${channel(1)}, ${channel(3)}, ${channel(5)}, ${GLOW_OPACITY})`;
};

const isGlowCell = (x: number, y: number) => {
  const rise = Math.max(
    0,
    Math.min(1, (y - GLOW_FIRST_ROW) / (TILE_CELLS - GLOW_FIRST_ROW))
  );
  return BAYER_4X4[y % 4][x % 4] < rise * GLOW_DENSITY * BAYER_LEVELS;
};

// The icon over the glow, with a one-cell shadow down and to the right.
const buildTileRows = (icon: readonly string[]) => {
  const left = Math.floor((TILE_CELLS - (icon[0]?.length ?? 0)) / 2);
  const top = Math.floor((TILE_CELLS - icon.length) / 2);
  const inkAt = (x: number, y: number) => {
    const cell = icon[y - top]?.[x - left];
    return cell && cell !== "." ? cell : null;
  };

  return Array.from({ length: TILE_CELLS }, (_, y) =>
    Array.from({ length: TILE_CELLS }, (_, x) => {
      const ink = inkAt(x, y);
      if (ink) return ink;
      if (inkAt(x - 1, y - 1)) return "s";
      return isGlowCell(x, y) ? "g" : ".";
    }).join("")
  );
};

// A Hydra pixel icon over a dithered glow, for the boards without a cover.
export function RivalTile({
  metric,
  days = 0,
}: Readonly<{ metric: string; days?: number }>) {
  const stage = metric === STREAK_METRIC ? getStreakStageIndex(days) : null;
  const art = useMemo((): {
    rows: string[];
    colors: Record<string, string>;
  } => {
    if (stage !== null) {
      const flame = FLAME_STAGE_ART[stage];
      return {
        rows: buildTileRows(flame.rows),
        colors: {
          ...flame.colors,
          s: SHADOW_COLOR,
          g: toGlow(flame.colors["#"]),
        },
      };
    }
    const { rows, glow } = METRIC_ART[metric] ?? {
      rows: PIXEL_ICONS.cup,
      glow: DEFAULT_GLOW,
    };
    return {
      rows: buildTileRows(rows),
      colors: { "#": INK_COLOR, s: SHADOW_COLOR, g: toGlow(glow) },
    };
  }, [metric, stage]);

  return (
    <span className="leaderboards-rival__tile" aria-hidden="true">
      <PixelArt rows={art.rows} colors={art.colors} size={RIVAL_TILE_SIZE} />
    </span>
  );
}
