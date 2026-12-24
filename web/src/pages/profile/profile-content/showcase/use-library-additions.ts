import { useCallback, useState } from "react";
import { useTranslation } from "react-i18next";
import { useAppSelector, useLibrary, useToast } from "@renderer/hooks";
import { selectLibraryPresentationIndex } from "@renderer/features/library-presentation";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import { AuthPage } from "@shared";
import { getLibraryKey, type ProfileLibraryGame } from "./library-model";

export type LibraryAddition = "none" | "owned" | "added";

export function useLibraryAdditions() {
  const { t } = useTranslation("user_profile");
  const { showSuccessToast, showErrorToast } = useToast();
  const { updateLibrary } = useLibrary();
  const isSignedIn = useAppSelector((state) =>
    Boolean(state.userDetails.userDetails)
  );
  const isLibraryReady = useAppSelector(
    (state) => state.library.hasLoaded && !state.library.isSyncingRemote
  );
  const { owned, catalogue } = useAppSelector(selectLibraryPresentationIndex);
  const [additions, setAdditions] = useState<ReadonlyMap<string, boolean>>(
    new Map()
  );
  const [pending, setPending] = useState<ReadonlySet<string>>(new Set());

  const getAddition = useCallback(
    (game: ProfileLibraryGame): LibraryAddition => {
      const key = getLibraryKey(game);
      const wasAdded = additions.get(key);
      if (wasAdded !== undefined) return wasAdded ? "added" : "none";
      return owned.has(key) ||
        catalogue.has(getLibraryKey(game.catalogueGame ?? game))
        ? "owned"
        : "none";
    },
    [additions, catalogue, owned]
  );

  const toggleAddition = useCallback(
    async (game: ProfileLibraryGame) => {
      if (!isSignedIn) {
        void bridge.openAuthWindow(AuthPage.SignIn);
        return;
      }

      const key = getLibraryKey(game);
      const addition = getAddition(game);
      if (!isLibraryReady || addition === "owned" || pending.has(key)) return;

      const isAdding = addition === "none";
      const setAdded = (isAdded: boolean) =>
        setAdditions((current) => new Map(current).set(key, isAdded));

      setAdded(isAdding);
      setPending((current) => new Set(current).add(key));
      try {
        if (isAdding) {
          await bridge.addGameToLibrary(
            game.shop,
            game.objectId,
            game.title,
            game.platform ?? null
          );
        } else {
          await bridge.removeGameFromLibrary(game.shop, game.objectId);
        }
        showSuccessToast(
          t(isAdding ? "game_added_to_library" : "game_removed_from_library", {
            game: game.title,
          })
        );
        void updateLibrary();
      } catch (error) {
        logger.error("Failed to update the library from a profile", error);
        setAdded(!isAdding);
        showErrorToast(t("game_library_failed"));
      } finally {
        setPending((current) => {
          const next = new Set(current);
          next.delete(key);
          return next;
        });
      }
    },
    [
      getAddition,
      isLibraryReady,
      isSignedIn,
      pending,
      showErrorToast,
      showSuccessToast,
      t,
      updateLibrary,
    ]
  );

  return { getAddition, toggleAddition };
}
