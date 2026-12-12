import { useCallback, useMemo } from "react";
import { useFormat } from "./use-format";
import { useTranslation } from "react-i18next";
import { buildGameDetailsPath } from "@renderer/helpers";
import { MAX_MINUTES_TO_SHOW_IN_PLAYTIME } from "@renderer/constants";
import { getDisplayedPlayTimeInMilliseconds } from "@shared";
import { LibraryGame } from "@types";

// Under a minute reads as "0 minutes", which says nothing.
const MIN_PLAYTIME_TO_SHOW_MS = 60_000;

export function useGameCard(
  game: LibraryGame,
  onContextMenu: (game: LibraryGame, position: { x: number; y: number }) => void
) {
  const { t } = useTranslation("library");
  const { numberFormatter } = useFormat();

  const formatPlayTime = useCallback(
    (playTimeInMilliseconds = 0, isShort = false) => {
      const minutes = playTimeInMilliseconds / 60000;

      if (minutes < MAX_MINUTES_TO_SHOW_IN_PLAYTIME) {
        return t(isShort ? "amount_minutes_short" : "amount_minutes", {
          amount: minutes.toFixed(0),
        });
      }

      const hours = minutes / 60;
      const hoursKey = isShort ? "amount_hours_short" : "amount_hours";
      const hoursAmount = isShort
        ? Math.floor(hours)
        : numberFormatter.format(hours);

      return t(hoursKey, { amount: hoursAmount });
    },
    [numberFormatter, t]
  );

  const playTimeInMilliseconds = getDisplayedPlayTimeInMilliseconds(game);
  const hasPlayTime = playTimeInMilliseconds >= MIN_PLAYTIME_TO_SHOW_MS;

  const gamePath = useMemo(
    () => buildGameDetailsPath({ ...game, ...game.catalogueGame }),
    [game]
  );

  const handleContextMenuClick = useCallback(
    (e: React.MouseEvent) => {
      // Shift+right-click keeps the browser's own link menu (open in a new
      // tab, copy link).
      if (e.shiftKey) return;
      e.preventDefault();
      e.stopPropagation();
      onContextMenu(game, { x: e.clientX, y: e.clientY });
    },
    [game, onContextMenu]
  );

  const handleMenuButtonClick = useCallback(
    (e: React.MouseEvent<HTMLElement>) => {
      e.preventDefault();
      e.stopPropagation();
      const rect = e.currentTarget.getBoundingClientRect();
      onContextMenu(game, { x: rect.left, y: rect.bottom + 4 });
    },
    [game, onContextMenu]
  );

  return {
    formatPlayTime,
    playTimeInMilliseconds,
    hasPlayTime,
    gamePath,
    handleContextMenuClick,
    handleMenuButtonClick,
  };
}
