import { useMemo } from "react";
import type { ShopItem } from "../catalogue/shop-model";
import { SceneArt } from "./scene-art";
import { artLeft, type SceneProps } from "./use-scene";

const COLUMNS = 2;
const ART_WIDTH = 524;
const TILE_HEIGHT = 156;
const MIN_TILES = 4;
const MAX_ITEMS = 16;
const SECONDS_PER_TILE = [10, 12] as const;

const fillColumn = (items: readonly ShopItem[], column: number) => {
  const own =
    items.length < COLUMNS * 2
      ? [...items.slice(column % items.length), ...items].slice(0, items.length)
      : items.filter((_, index) => index % COLUMNS === column);
  const rounds = Math.ceil(MIN_TILES / own.length);
  return Array.from({ length: rounds }, () => own).flat();
};

export function ColumnsScene({ isActive, width, items }: Readonly<SceneProps>) {
  const columns = useMemo(() => {
    const shown = items.slice(0, MAX_ITEMS);
    return SECONDS_PER_TILE.map((_, column) => fillColumn(shown, column));
  }, [items]);

  return (
    <div
      className="shop-scene shop-scene--columns"
      data-active={isActive}
      style={{ left: artLeft(width, ART_WIDTH), width: ART_WIDTH }}
    >
      {columns.map((tiles, column) => (
        <div
          key={SECONDS_PER_TILE[column]}
          className="shop-scene__column"
          style={{
            animationDuration: `${tiles.length * SECONDS_PER_TILE[column]}s`,
          }}
        >
          {[...tiles, ...tiles].map((item, index) => (
            <span key={`${index}:${item.id}`} className="shop-scene__block">
              <SceneArt item={item} side={TILE_HEIGHT} />
            </span>
          ))}
        </div>
      ))}
    </div>
  );
}
