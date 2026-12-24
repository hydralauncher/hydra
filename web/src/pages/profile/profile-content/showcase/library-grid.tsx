import { useLayoutEffect, useRef, useState } from "react";
import type { CSSProperties, ReactNode } from "react";
import { useWindowVirtualizer } from "@tanstack/react-virtual";
import { getLibraryKey, type ProfileLibraryGame } from "./library-model";
import "./library-grid.scss";

const PHONE_QUERY = "(max-width: 719px)";
const FIVE_COLUMNS_WIDTH = 720;
const FOUR_COLUMNS_WIDTH = 560;
const COLUMN_GAP = 16;
const PHONE_COLUMN_GAP = 12;
const ROW_GAP = 24;
const PHONE_ROW_GAP = 18;
const COVER_RATIO = 3 / 2;
const TEXT_HEIGHT = 46;
const ROW_OVERSCAN = 2;

interface GridLayout {
  columns: number;
  rowHeight: number;
  rowGap: number;
  scrollMargin: number;
}

const getLayout = (width: number, scrollMargin: number): GridLayout => {
  const isPhone = window.matchMedia(PHONE_QUERY).matches;
  const columnGap = isPhone ? PHONE_COLUMN_GAP : COLUMN_GAP;
  let columns = 3;
  if (isPhone) columns = 2;
  else if (width >= FIVE_COLUMNS_WIDTH) columns = 5;
  else if (width >= FOUR_COLUMNS_WIDTH) columns = 4;

  const coverWidth = (width - columnGap * (columns - 1)) / columns;
  return {
    columns,
    rowHeight: coverWidth * COVER_RATIO + TEXT_HEIGHT,
    rowGap: isPhone ? PHONE_ROW_GAP : ROW_GAP,
    scrollMargin,
  };
};

const isSameLayout = (a: GridLayout, b: GridLayout) =>
  a.columns === b.columns &&
  a.rowHeight === b.rowHeight &&
  a.rowGap === b.rowGap &&
  a.scrollMargin === b.scrollMargin;

interface LibraryGridProps {
  games: ProfileLibraryGame[];
  renderGame: (game: ProfileLibraryGame) => ReactNode;
}

function LibraryRows({
  games,
  renderGame,
  layout,
}: Readonly<LibraryGridProps & { layout: GridLayout }>) {
  const { columns, rowHeight, rowGap, scrollMargin } = layout;
  const virtualizer = useWindowVirtualizer({
    count: Math.ceil(games.length / columns),
    estimateSize: () => rowHeight,
    gap: rowGap,
    overscan: ROW_OVERSCAN,
    scrollMargin,
    initialOffset: () => window.scrollY,
  });

  useLayoutEffect(() => {
    virtualizer.measure();
  }, [virtualizer, rowHeight, rowGap]);

  return (
    <div
      className="library-grid__rows"
      style={{ height: virtualizer.getTotalSize() }}
    >
      {virtualizer.getVirtualItems().map((row) => (
        <ul
          key={row.key}
          className="library-grid__row"
          style={
            {
              "--library-columns": columns,
              transform: `translateY(${row.start - scrollMargin}px)`,
            } as CSSProperties
          }
        >
          {games
            .slice(row.index * columns, (row.index + 1) * columns)
            .map((game) => (
              <li key={getLibraryKey(game)} className="library-grid__item">
                {renderGame(game)}
              </li>
            ))}
        </ul>
      ))}
    </div>
  );
}

export function LibraryGrid({ games, renderGame }: Readonly<LibraryGridProps>) {
  const gridRef = useRef<HTMLDivElement>(null);
  const [layout, setLayout] = useState<GridLayout | null>(null);

  useLayoutEffect(() => {
    const grid = gridRef.current;
    if (!grid) return undefined;

    const measure = () => {
      const { width, top } = grid.getBoundingClientRect();
      if (!width) return;
      const next = getLayout(width, Math.round(top + window.scrollY));
      setLayout((current) =>
        current && isSameLayout(current, next) ? current : next
      );
    };

    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(grid);
    observer.observe(document.body);
    return () => observer.disconnect();
  }, []);

  return (
    <div ref={gridRef} className="library-grid">
      {layout && (
        <LibraryRows games={games} renderGame={renderGame} layout={layout} />
      )}
    </div>
  );
}
