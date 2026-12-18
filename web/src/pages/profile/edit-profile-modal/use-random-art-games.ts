import { useMemo } from "react";
import { useWidgetLibrary } from "../profile-widgets/widgets/use-widget-library";

const TOP_PLAYED = 20;
export const PHOTO_GAMES = 3;
export const BANNER_GAMES = 4;

const shuffle = <T>(items: readonly T[]) => {
  const copy = [...items];
  for (let index = copy.length - 1; index > 0; index--) {
    const other = Math.floor(Math.random() * (index + 1));
    [copy[index], copy[other]] = [copy[other], copy[index]];
  }
  return copy;
};

export function useRandomArtGames() {
  const library = useWidgetLibrary();

  return useMemo(() => {
    const picked = shuffle(
      [...(library ?? [])]
        .sort((a, b) => b.playTimeInSeconds - a.playTimeInSeconds)
        .slice(0, TOP_PLAYED)
    );
    return {
      photoGames: picked.slice(0, PHOTO_GAMES),
      bannerGames: picked.slice(PHOTO_GAMES, PHOTO_GAMES + BANNER_GAMES),
    };
  }, [library]);
}
