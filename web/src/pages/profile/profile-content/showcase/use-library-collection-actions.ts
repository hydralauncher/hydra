import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import { getGameCollectionIds } from "@renderer/helpers";
import { useGameCollections, useLibrary, useToast } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import type { GameCollection } from "@types";
import { buildProfileCollectionPath } from "@shared";

const NAME_ERRORS = {
  "game/collection-name-already-in-use": "collection_name_already_in_use",
  "game/collection-name-required": "collection_name_required",
  "game/collection-limit-reached": "collection_limit_reached",
} as const;

const readErrorCode = (error: unknown) => {
  const message = error instanceof Error ? error.message : "";
  const answer = (error as { response?: { data?: { message?: unknown } } })
    ?.response?.data?.message;
  const text = `${message} ${typeof answer === "string" ? answer : ""}`;
  return (Object.keys(NAME_ERRORS) as (keyof typeof NAME_ERRORS)[]).find(
    (code) => text.includes(code)
  );
};

export function useLibraryCollectionActions(userId: string) {
  const { t } = useTranslation(["user_profile", "library", "sidebar"]);
  const { showSuccessToast, showErrorToast } = useToast();
  const { collections, createCollection, loadCollections } =
    useGameCollections();
  const { library, updateLibrary } = useLibrary();

  const describeError = useCallback(
    (error: unknown, fallback: string) => {
      const code = readErrorCode(error);
      if (code) return t(NAME_ERRORS[code], { ns: "sidebar" });
      logger.error("Failed to save the collection", error);
      return fallback;
    },
    [t]
  );

  const create = useCallback(
    async (name: string): Promise<GameCollection | string> => {
      if (!name) return t("collection_name_required", { ns: "sidebar" });
      try {
        const collection = await createCollection(name);
        showSuccessToast(t("collection_created", { ns: "sidebar" }));
        return collection;
      } catch (error) {
        return describeError(
          error,
          t("failed_create_collection", { ns: "sidebar" })
        );
      }
    },
    [createCollection, describeError, showSuccessToast, t]
  );

  const rename = useCallback(
    async (collection: GameCollection, name: string) => {
      if (!name) return t("collection_name_required", { ns: "sidebar" });
      if (name === collection.name.trim()) return null;
      const isTaken = collections.some(
        (other) =>
          other.id !== collection.id &&
          other.name.trim().toLocaleLowerCase() === name.toLocaleLowerCase()
      );
      if (isTaken) {
        return t("collection_name_already_in_use", { ns: "sidebar" });
      }
      try {
        await bridge.hydraApi.put(
          `/profile/games/collections/${collection.id}`,
          { data: { name }, needsAuth: true }
        );
        await loadCollections();
        return null;
      } catch (error) {
        return describeError(
          error,
          t("failed_rename_collection", { ns: "library" })
        );
      }
    },
    [collections, describeError, loadCollections, t]
  );

  const remove = useCallback(
    async (collection: GameCollection) => {
      try {
        await bridge.hydraApi.delete(
          `/profile/games/collections/${collection.id}`,
          { needsAuth: true }
        );
        await bridge.removeCollectionFromGames(collection.id);
        await Promise.all(
          library
            .filter(
              (game) =>
                game.shop === "custom" &&
                getGameCollectionIds(game).includes(collection.id)
            )
            .map((game) =>
              bridge.assignGameToCollection(
                game.shop,
                game.objectId,
                getGameCollectionIds(game).filter((id) => id !== collection.id)
              )
            )
        );
        await Promise.all([loadCollections(), updateLibrary()]);
        showSuccessToast(t("collection_deleted", { ns: "library" }));
        return true;
      } catch (error) {
        logger.error("Failed to delete the collection", error);
        showErrorToast(t("failed_delete_collection", { ns: "library" }));
        return false;
      }
    },
    [
      library,
      loadCollections,
      showErrorToast,
      showSuccessToast,
      t,
      updateLibrary,
    ]
  );

  const copyLink = useCallback(
    async (collection: GameCollection) => {
      try {
        await bridge.clipboard.writeText(
          `${window.location.origin}${buildProfileCollectionPath(userId, collection.id)}`
        );
        showSuccessToast(
          t("collection_link_copied", { name: collection.name })
        );
      } catch (error) {
        logger.error("Failed to copy the collection link", error);
      }
    },
    [showSuccessToast, t, userId]
  );

  return { create, rename, remove, copyLink };
}
