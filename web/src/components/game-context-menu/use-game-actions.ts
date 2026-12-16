import { useTranslation } from "react-i18next";
import {
  useGameCollections,
  useLibrary,
  useLibraryGamePresentation,
  useToast,
} from "@renderer/hooks";
import { useNavigate } from "react-router";
import { buildGameDetailsPath } from "@renderer/helpers";
import { logger } from "@renderer/logger";
import { useGameOptionsModal } from "@renderer/context/game-options-modal/game-options-modal.context";
import type { GameSettingsCategoryId } from "@renderer/pages/game-details/modals/game-options-modal/types";
import type { GameContextMenuGame } from "./game-context-menu.types";
import { applyLibraryGroupAction } from "@shared";

import { bridge } from "@renderer/platform";

const notify = (event: string, detail: Record<string, unknown>) => {
  try {
    window.dispatchEvent(new CustomEvent(event, { detail }));
  } catch {
    /* empty */
  }
};

/**
 * The library actions a browser can run: favorites, pins, removal, and
 * opening the game page's download options or options modal. Playing,
 * shortcuts, folders and file removal need the desktop app.
 */
export function useGameActions(requestedGame: GameContextMenuGame) {
  const { t } = useTranslation("game_details");
  const { showSuccessToast, showErrorToast } = useToast();
  const { library, updateLibrary } = useLibrary();
  const group = useLibraryGamePresentation(requestedGame);
  const game = group?.operationalGame ?? requestedGame;
  const members = group?.members ?? [game];
  const { loadCollections } = useGameCollections();
  const navigate = useNavigate();
  const { openGameOptionsModal } = useGameOptionsModal();

  const handleToggleFavorite = async (
    isFavorite = Boolean(group?.favorite ?? game.favorite)
  ) => {
    try {
      await applyLibraryGroupAction(members, (member) =>
        isFavorite
          ? bridge.removeGameFromFavorites(member.shop, member.objectId)
          : bridge.addGameToFavorites(member.shop, member.objectId)
      );
      showSuccessToast(
        t(
          isFavorite ? "game_removed_from_favorites" : "game_added_to_favorites"
        )
      );
      notify("hydra:game-favorite-toggled", {
        shop: game.shop,
        objectId: game.objectId,
        favorite: !isFavorite,
      });
    } catch (error) {
      showErrorToast(t("failed_update_favorites"));
      logger.error("Failed to toggle favorite", error);
      throw error;
    } finally {
      await updateLibrary();
    }
  };

  const handleOpenDownloadOptions = () => {
    navigate(buildGameDetailsPath({ ...game, objectId: game.objectId }), {
      state: { openRepacks: true },
    });
    notify("hydra:openRepacks", { objectId: game.objectId });
  };

  const handleOpenGameOptions = (initialCategory?: GameSettingsCategoryId) => {
    const libraryGame = library.find(
      (item) => item.objectId === game.objectId && item.shop === game.shop
    );

    if (libraryGame) {
      openGameOptionsModal(libraryGame, initialCategory);
      return;
    }

    navigate(buildGameDetailsPath({ ...game, objectId: game.objectId }), {
      state: { openGameOptions: true },
    });
    notify("hydra:openGameOptions", { objectId: game.objectId });
  };

  const handleTogglePin = async () => {
    try {
      const isPinned = group?.isPinned ?? game.isPinned;
      await applyLibraryGroupAction(members, (member) =>
        bridge.toggleGamePin(member.shop, member.objectId, !isPinned)
      );
      showSuccessToast(
        t(isPinned ? "game_removed_from_pinned" : "game_added_to_pinned")
      );
      notify("hydra:game-pin-toggled", {
        shop: game.shop,
        objectId: game.objectId,
        pinned: !isPinned,
      });
    } catch (error) {
      showErrorToast(t("failed_update_pinned"));
      logger.error("Failed to toggle pin", error);
    } finally {
      await updateLibrary();
    }
  };

  const handleRemoveFromLibrary = async () => {
    try {
      await applyLibraryGroupAction(members, (member) =>
        bridge.removeGameFromLibrary(member.shop, member.objectId)
      );
      showSuccessToast(t("game_removed_from_library"));
      notify("hydra:game-removed-from-library", {
        shop: game.shop,
        objectId: game.objectId,
      });
    } catch (error) {
      showErrorToast(t("failed_remove_from_library"));
      logger.error("Failed to remove from library", error);
    } finally {
      await Promise.all([updateLibrary(), loadCollections()]);
    }
  };

  return {
    hasRepacks: true,
    handleToggleFavorite,
    handleOpenDownloadOptions,
    handleTogglePin,
    handleRemoveFromLibrary,
    handleOpenGameOptions,
  };
}
