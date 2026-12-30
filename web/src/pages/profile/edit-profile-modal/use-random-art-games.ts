import { useMemo } from "react";
import { useWidgetLibrary } from "../profile-widgets/widgets/use-widget-library";

const TOP_PLAYED = 20;
const BANNER_GAMES = 4;

const shuffle = <T>(items: readonly T[]) => {
  const copy = [...items];
  for (let index = copy.length - 1; index > 0; index--) {
    const other = Math.floor(Math.random() * (index + 1));
    [copy[index], copy[other]] = [copy[other], copy[index]];
  }
  return copy;
};

export function useRandomArtGames(enabled: boolean) {
  const library = useWidgetLibrary(enabled);

  return useMemo(
    () =>
      shuffle(
        [...(library ?? [])]
          .sort((a, b) => b.playTimeInSeconds - a.playTimeInSeconds)
          .slice(0, TOP_PLAYED)
      ).slice(0, BANNER_GAMES),
    [library]
  );
}
