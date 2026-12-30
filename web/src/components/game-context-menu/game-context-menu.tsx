import { useTranslation } from "react-i18next";
import { useEffect, useState } from "react";
import { AuthPage, applyLibraryGroupAction } from "@shared";
import {
  HeartIcon,
  HeartFillIcon,
  PlusIcon,
  GearIcon,
  PencilIcon,
  FileDirectoryIcon,
  FileDirectoryFillIcon,
  XIcon,
  PinIcon,
  PinSlashIcon,
  EyeClosedIcon,
  LockIcon,
} from "@primer/octicons-react";
import {
  ContextMenu,
  ContextMenuItemData,
  ContextMenuProps,
  CreateCollectionModal,
  useGameActions,
} from "..";
import {
  useGameCollections,
  useToast,
  useUserDetails,
  useLibrary,
  useLibraryGamePresentation,
  useSelectedCollectionId,
} from "@renderer/hooks";
import { useCollectionContextMenu } from "@renderer/context";
import { getGameCollectionIds } from "@renderer/helpers";
import { logger } from "@renderer/logger";
import { RemoveGameFromLibraryModal } from "@renderer/pages/game-details/modals/remove-from-library-modal";
import type { GameCollection } from "@types";
import type { GameContextMenuGame } from "./game-context-menu.types";

import { bridge } from "@renderer/platform";
interface GameContextMenuProps extends Omit<ContextMenuProps, "items"> {
  game: GameContextMenuGame;
  onPinToggle?: () => void;
  isPinned?: boolean;
  onCollectionContextMenu?: (
    event: React.MouseEvent<HTMLElement>,
    collection: GameCollection
  ) => void;
}

const FAVORITES_COLLECTION_ID = "__favorites__";

export function GameContextMenu({
  game,
  onPinToggle,
  isPinned,
  onCollectionContextMenu,
  visible,
  position,
  onClose,
}: GameContextMenuProps) {
  const { t } = useTranslation("game_details");
  const { showSuccessToast, showErrorToast } = useToast();
  const { userDetails } = useUserDetails();
  const group = useLibraryGamePresentation(game);
  const preferenceGame = group ?? game;
  const isCustomGame = game.shop === "custom";
  const { updateLibrary } = useLibrary();
  const [showConfirmRemoveLibrary, setShowConfirmRemoveLibrary] =
    useState(false);
  const [showCreateCollectionModal, setShowCreateCollectionModal] =
    useState(false);
  const [localCollectionIds, setLocalCollectionIds] = useState<string[]>(() =>
    getGameCollectionIds(preferenceGame)
  );
  const [isFavoriteSelected, setIsFavoriteSelected] = useState(
    Boolean(preferenceGame.favorite)
  );
  const [pendingCollectionId, setPendingCollectionId] = useState<string | null>(
    null
  );
  const [isFavoritePending, setIsFavoritePending] = useState(false);
  const [isVisibilityPending, setIsVisibilityPending] = useState(false);
  const [visibility, setVisibility] = useState({
    isHiddenFromOthers: Boolean(preferenceGame.isHiddenFromOthers),
    isConcealed: Boolean(preferenceGame.isConcealed),
  });
  const {
    collections,
    isLoading: isCollectionsLoading,
    loadCollections,
    assignGameToCollection,
  } = useGameCollections();
  const {
    handleToggleFavorite,
    handleTogglePin,
    handleRemoveFromLibrary,
    handleOpenGameOptions,
  } = useGameActions(game);
  const isDeleting = false;
  const { isCollectionContextMenuOrModalOpen } = useCollectionContextMenu();
  const selectedCollectionId = useSelectedCollectionId();

  useEffect(() => {
    if (!visible) {
      setShowConfirmRemoveLibrary(false);
    }
  }, [visible]);

  useEffect(() => {
    if (!visible || !userDetails) return;
    void loadCollections();
  }, [visible, loadCollections, userDetails]);

  useEffect(() => {
    if (!visible) return;

    setLocalCollectionIds(getGameCollectionIds(preferenceGame));
    setIsFavoriteSelected(Boolean(preferenceGame.favorite));
    setVisibility({
      isHiddenFromOthers: Boolean(preferenceGame.isHiddenFromOthers),
      isConcealed: Boolean(preferenceGame.isConcealed),
    });
  }, [visible, preferenceGame]);

  const handleVisibilityChange = async (
    field: "isHiddenFromOthers" | "isConcealed",
    value: boolean
  ) => {
    if (isVisibilityPending) return;
    setIsVisibilityPending(true);
    try {
      await applyLibraryGroupAction(group?.members ?? [game], (member) =>
        bridge.setGameVisibility(member.shop, member.objectId, field, value)
      );
      setVisibility((previous) => ({ ...previous, [field]: value }));
      window.dispatchEvent(new Event("hydra:game-visibility-updated"));
      showSuccessToast(t("game_visibility_updated"));
      onClose();
    } catch (error) {
      logger.error("Failed to update game visibility", error);
      showErrorToast(t("failed_update_game_visibility"));
    } finally {
      await updateLibrary();
      setIsVisibilityPending(false);
    }
  };

  const handleAssignGameCollection = async (collectionId: string) => {
    if (pendingCollectionId || isFavoritePending) return;

    const isCurrentlyAssigned = localCollectionIds.includes(collectionId);
    const nextCollectionIds = isCurrentlyAssigned
      ? localCollectionIds.filter((id) => id !== collectionId)
      : [...localCollectionIds, collectionId];

    setPendingCollectionId(collectionId);

    try {
      await assignGameToCollection(game, nextCollectionIds);

      setLocalCollectionIds(nextCollectionIds);

      showSuccessToast(t("game_collection_updated"));

      if (isCurrentlyAssigned && selectedCollectionId === collectionId) {
        onClose();
      }
    } catch (error) {
      logger.error("Failed to update game collection", error);
      showErrorToast(t("failed_update_game_collection"));
    } finally {
      setPendingCollectionId(null);
    }
  };

  const handleToggleFavoriteStatus = async () => {
    if (isFavoritePending || pendingCollectionId) return;

    const isAddingToFavorites = !isFavoriteSelected;

    setIsFavoritePending(true);

    try {
      await handleToggleFavorite(isFavoriteSelected);

      setIsFavoriteSelected((currentValue) => !currentValue);

      if (
        !isAddingToFavorites &&
        selectedCollectionId === FAVORITES_COLLECTION_ID
      ) {
        onClose();
      }
    } catch (error) {
      void error;
    } finally {
      setIsFavoritePending(false);
    }
  };

  // The account keeps no collections for custom games.
  const assignableCollections = isCustomGame ? [] : collections;
  const collectionSubmenu: ContextMenuItemData[] = [
    {
      id: "favorite",
      label: t("favorites", { ns: "sidebar" }),
      icon: isFavoriteSelected ? (
        <HeartFillIcon size={16} />
      ) : (
        <HeartIcon size={16} />
      ),
      onClick: () => {
        void handleToggleFavoriteStatus();
      },
      closeOnClick: false,
      disabled: isDeleting,
    },
    ...assignableCollections.map((collection) => ({
      id: `collection-${collection.id}`,
      label: collection.name,
      icon: localCollectionIds.includes(collection.id) ? (
        <FileDirectoryFillIcon size={16} />
      ) : (
        <FileDirectoryIcon size={16} />
      ),
      onClick: () => {
        void handleAssignGameCollection(collection.id);
      },
      onContextMenu: onCollectionContextMenu
        ? (event: React.MouseEvent<HTMLElement>) => {
            event.preventDefault();
            event.stopPropagation();
            onCollectionContextMenu(event, collection);
          }
        : undefined,
      closeOnClick: false,
      disabled: isDeleting,
    })),
    ...(isCustomGame
      ? []
      : [
          {
            id: "collection-create",
            label: t("create_collection"),
            icon: <PlusIcon size={16} />,
            separator: collections.length > 0,
            onClick: () => {
              if (!userDetails) {
                bridge.openAuthWindow(AuthPage.SignIn);
                return;
              }

              setShowCreateCollectionModal(true);
            },
            closeOnClick: false,
            disabled: isDeleting || Boolean(pendingCollectionId),
          },
        ]),
  ];

  const items: ContextMenuItemData[] = [
    {
      id: "collection",
      label: t("collection"),
      icon: <FileDirectoryIcon size={16} />,
      onClick: () => {
        void loadCollections();
      },
      disabled: isDeleting || isFavoritePending || Boolean(pendingCollectionId),
      submenu: isCollectionsLoading
        ? [
            {
              id: "collection-loading",
              label: t("loading"),
              disabled: true,
            },
          ]
        : collectionSubmenu,
    },
    {
      id: "manage",
      label: t("options"),
      icon: <GearIcon size={16} />,
      disabled: isDeleting,
      submenu: [
        ...(isCustomGame
          ? []
          : [
              {
                id: "pin-game",
                label:
                  (isPinned ?? preferenceGame.isPinned ?? false)
                    ? t("unpin_game")
                    : t("pin_game"),
                icon:
                  (isPinned ?? preferenceGame.isPinned ?? false) ? (
                    <PinSlashIcon size={16} />
                  ) : (
                    <PinIcon size={16} />
                  ),
                onClick: onPinToggle ?? handleTogglePin,
                disabled: isDeleting,
              },
            ]),
        {
          id: "hide-game",
          label: visibility.isHiddenFromOthers
            ? t("unhide_game")
            : t("hide_game"),
          icon: <EyeClosedIcon size={16} />,
          onClick: () =>
            void handleVisibilityChange(
              "isHiddenFromOthers",
              !visibility.isHiddenFromOthers
            ),
          closeOnClick: false,
          disabled: isDeleting || isVisibilityPending || !userDetails,
        },
        {
          id: "conceal-game",
          label: visibility.isConcealed ? t("reveal_game") : t("conceal_game"),
          icon: <LockIcon size={16} />,
          onClick: () =>
            void handleVisibilityChange("isConcealed", !visibility.isConcealed),
          closeOnClick: false,
          disabled: isDeleting || isVisibilityPending || !userDetails,
        },
        {
          id: "remove-library",
          label: t("remove_from_library"),
          icon: <XIcon size={16} />,
          onClick: () => setShowConfirmRemoveLibrary(true),
          disabled: isDeleting,
          danger: true,
          closeOnClick: false,
        },
      ],
    },
    {
      id: "properties",
      label: t("properties"),
      separator: true,
      icon: <PencilIcon size={16} />,
      onClick: () => handleOpenGameOptions(),
      disabled: isDeleting,
    },
  ];

  let forceOpenSubmenuId: string | undefined;
  if (showConfirmRemoveLibrary) {
    forceOpenSubmenuId = "manage";
  } else if (isCollectionContextMenuOrModalOpen || showCreateCollectionModal) {
    forceOpenSubmenuId = "collection";
  }

  return (
    <>
      <ContextMenu
        items={items}
        visible={visible}
        position={position}
        onClose={onClose}
        forceOpenSubmenuId={forceOpenSubmenuId}
        className="context-menu--game-not-installed"
      />

      <CreateCollectionModal
        visible={showCreateCollectionModal}
        onClose={() => setShowCreateCollectionModal(false)}
        onCreated={(collection) => {
          void (async () => {
            const nextCollectionIds = Array.from(
              new Set([...localCollectionIds, collection.id])
            );

            setPendingCollectionId(collection.id);

            try {
              await assignGameToCollection(game, nextCollectionIds);
              setLocalCollectionIds(nextCollectionIds);
              showSuccessToast(t("game_collection_updated"));
            } catch (error) {
              logger.error("Failed to add game to new collection", error);
              showErrorToast(t("failed_update_game_collection"));
            } finally {
              setPendingCollectionId(null);
            }
          })();
        }}
      />

      <RemoveGameFromLibraryModal
        visible={showConfirmRemoveLibrary}
        game={game}
        onClose={() => setShowConfirmRemoveLibrary(false)}
        removeGameFromLibrary={async () => {
          setShowConfirmRemoveLibrary(false);
          onClose();
          await handleRemoveFromLibrary();
        }}
      />
    </>
  );
}
