import { useLayoutEffect, useMemo, useRef, useState } from "react";
import type { ReactNode } from "react";
import { useWindowVirtualizer } from "@tanstack/react-virtual";
import type { UserGame } from "@types";

const GRID_GAP = 16;
const COVER_ASPECT_RATIO = 3 / 2;
const UNMEASURED_ROW_HEIGHT = 300;
const ROW_OVERSCAN = 2;

// Mirrors .profile-content__games-grid:
// `repeat(auto-fill, minmax(180px, 1fr))`, 140px on phones.
const MIN_COVER_WIDTH = 180;
const PHONE_MIN_COVER_WIDTH = 140;
const PHONE_QUERY = "(max-width: 719px)";

export const getProfileGridColumns = (listWidth: number) => {
  const minWidth = window.matchMedia(PHONE_QUERY).matches
    ? PHONE_MIN_COVER_WIDTH
    : MIN_COVER_WIDTH;
  return Math.max(
    1,
    Math.floor((listWidth + GRID_GAP) / (minWidth + GRID_GAP))
  );
};

interface ProfileLibraryGridProps {
  games: UserGame[];
  getKey: (game: UserGame) => string;
  renderGame: (game: UserGame) => ReactNode;
}

/** Virtualized against the window: the document is the page's scroller. */
export function ProfileLibraryGrid({
  games,
  getKey,
  renderGame,
}: Readonly<ProfileLibraryGridProps>) {
  const listRef = useRef<HTMLDivElement>(null);
  const [layout, setLayout] = useState({
    columns: 2,
    listWidth: 0,
    scrollMargin: 0,
  });

  useLayoutEffect(() => {
    const list = listRef.current;
    // The page's container query box (.container): it resizes with the
    // sidebar and the window, and the rail moving under the column.
    const queryContainer = list?.closest<HTMLElement>(".container");
    if (!list || !queryContainer) return;

    const measure = () => {
      const listWidth = list.clientWidth;
      const columns = getProfileGridColumns(listWidth);
      const scrollMargin = Math.round(
        list.getBoundingClientRect().top + window.scrollY
      );
      setLayout((previous) =>
        previous.columns === columns &&
        previous.listWidth === listWidth &&
        previous.scrollMargin === scrollMargin
          ? previous
          : { columns, listWidth, scrollMargin }
      );
    };

    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(queryContainer);
    observer.observe(list);
    observer.observe(document.body);
    return () => observer.disconnect();
  }, []);

  const { columns, listWidth, scrollMargin } = layout;

  const rows = useMemo(() => {
    const result: UserGame[][] = [];
    for (let index = 0; index < games.length; index += columns) {
      result.push(games.slice(index, index + columns));
    }
    return result;
  }, [games, columns]);

  const estimatedRowHeight =
    listWidth > 0
      ? Math.round(
          ((listWidth - GRID_GAP * (columns - 1)) / columns) *
            COVER_ASPECT_RATIO
        ) + GRID_GAP
      : UNMEASURED_ROW_HEIGHT;

  const virtualizer = useWindowVirtualizer({
    count: rows.length,
    estimateSize: () => estimatedRowHeight,
    overscan: ROW_OVERSCAN,
    scrollMargin,
  });

  return (
    <div
      ref={listRef}
      style={{ height: virtualizer.getTotalSize(), position: "relative" }}
    >
      {virtualizer.getVirtualItems().map((row) => (
        <ul
          key={row.key}
          data-index={row.index}
          ref={virtualizer.measureElement}
          className="profile-content__games-grid"
          style={{
            position: "absolute",
            top: 0,
            left: 0,
            width: "100%",
            paddingBottom: GRID_GAP,
            transform: `translateY(${row.start - scrollMargin}px)`,
          }}
        >
          {rows[row.index].map((game) => (
            <li key={getKey(game)} style={{ listStyle: "none" }}>
              {renderGame(game)}
            </li>
          ))}
        </ul>
      ))}
    </div>
  );
}
