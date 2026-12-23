import { useContext, useEffect, useMemo, useState } from "react";
import { userProfileContext } from "@renderer/context";
import {
  getProfileLibraryFilter,
  readStoredProfilePlatform,
  readStoredProfileSort,
} from "@renderer/helpers";
import { LibraryTab } from "../library-tab";
import type { LibraryFilters } from "./tab-state";

export interface LibraryViewProps {
  filters: LibraryFilters;
  requestedCollectionId: string | null;
  onFiltersChange: (update: Partial<LibraryFilters>) => void;
  onRequestedCollectionHandled: () => void;
}

export function LibraryView(_props: Readonly<LibraryViewProps>) {
  const {
    userProfile,
    isMe,
    userStats,
    libraryGames,
    pinnedGames,
    hasMoreLibraryGames,
    isLoadingLibraryGames,
    hasLoadedLibraryGames,
    getUserLibraryGames,
    loadMoreLibraryGames,
  } = useContext(userProfileContext);
  const [storedSort, setStoredSort] = useState(readStoredProfileSort);
  const [platform, setPlatform] = useState(readStoredProfilePlatform);
  const hasActiveSubscription = Boolean(userProfile?.hasActiveSubscription);
  const sortBy =
    !hasActiveSubscription && storedSort === "achievementCount"
      ? "playedRecently"
      : storedSort;
  const filter = useMemo(() => getProfileLibraryFilter(platform), [platform]);
  const hasGames = libraryGames.length > 0 || pinnedGames.length > 0;

  useEffect(() => {
    void getUserLibraryGames(sortBy, true, filter, true);
    const refresh = () => void getUserLibraryGames(sortBy, true, filter);
    window.addEventListener("hydra:game-pin-toggled", refresh);
    return () => window.removeEventListener("hydra:game-pin-toggled", refresh);
  }, [filter, getUserLibraryGames, sortBy]);

  return (
    <LibraryTab
      sortBy={sortBy}
      onSortChange={(nextSort) => {
        setStoredSort(nextSort);
        localStorage.setItem("profile-sort-by", nextSort);
      }}
      platform={platform}
      onPlatformChange={(nextPlatform) => {
        setPlatform(nextPlatform);
        localStorage.setItem("profile-platform", nextPlatform);
      }}
      pinnedGames={pinnedGames}
      libraryGames={libraryGames}
      hasMoreLibraryGames={hasMoreLibraryGames}
      isAwaitingInitialLibrary={
        !hasLoadedLibraryGames || (isLoadingLibraryGames && !hasGames)
      }
      userStats={userStats}
      onLoadMore={() => {
        if (hasMoreLibraryGames && !isLoadingLibraryGames) {
          void loadMoreLibraryGames(sortBy, filter);
        }
      }}
      isMe={isMe}
      hasActiveSubscription={hasActiveSubscription}
    />
  );
}
