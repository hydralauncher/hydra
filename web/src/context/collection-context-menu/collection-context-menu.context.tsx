import {
  createContext,
  useCallback,
  useContext,
  useMemo,
  useState,
} from "react";
import { useTranslation } from "react-i18next";
import type { GameCollection } from "@types";
import {
  useGameCollections,
  useLibrary,
  useSelectCollection,
  useSelectedCollectionId,
  useToast,
} from "@renderer/hooks";
import { getGameCollectionIds } from "@renderer/helpers";
import { logger } from "@renderer/logger";
import {
  Button,
  ConfirmationModal,
  ContextMenu,
  Modal,
  TextField,
} from "@renderer/components";
import { PencilIcon, TrashIcon } from "@primer/octicons-react";

import "./collection-context-menu.context.scss";

import { bridge } from "@renderer/platform";
export interface CollectionContextMenuContextValue {
  openCollectionContextMenu: (
    event: React.MouseEvent<HTMLElement>,
    collection: GameCollection
  ) => void;
  isCollectionContextMenuOrModalOpen: boolean;
}

const CollectionContextMenuContext =
  createContext<CollectionContextMenuContextValue | null>(null);

export const useCollectionContextMenu = () => {
  const ctx = useContext(CollectionContextMenuContext);

  if (!ctx) {
    throw new Error(
      "useCollectionContextMenu must be used within CollectionContextMenuProvider"
    );
  }

  return ctx;
};

// The user fixes these in the rename form: not failures.
const isCollectionNameError = (error: unknown) =>
  error instanceof Error &&
  (error.message.includes("game/collection-name-already-in-use") ||
    error.message.includes("game/collection-name-required"));

export interface CollectionContextMenuProviderProps {
  children: React.ReactNode;
}

export function CollectionContextMenuProvider({
  children,
}: Readonly<CollectionContextMenuProviderProps>) {
  const selectedCollectionId = useSelectedCollectionId();
  const handleCollectionSelect = useSelectCollection();
  const { t } = useTranslation("library");
  const { showSuccessToast, showErrorToast } = useToast();
  const { loadCollections } = useGameCollections();
  const { library, updateLibrary } = useLibrary();

  const [collectionContextMenu, setCollectionContextMenu] = useState<{
    collection: GameCollection | null;
    visible: boolean;
    position: { x: number; y: number };
  }>({ collection: null, visible: false, position: { x: 0, y: 0 } });

  const [activeCollection, setActiveCollection] =
    useState<GameCollection | null>(null);
  const [showRenameCollectionModal, setShowRenameCollectionModal] =
    useState(false);
  const [collectionName, setCollectionName] = useState("");
  const [isRenamingCollection, setIsRenamingCollection] = useState(false);
  const [showDeleteCollectionModal, setShowDeleteCollectionModal] =
    useState(false);
  const [isDeletingCollection, setIsDeletingCollection] = useState(false);

  const handleOpenCollectionContextMenu = useCallback(
    (event: React.MouseEvent<HTMLElement>, collection: GameCollection) => {
      event.preventDefault();
      event.stopPropagation();

      setCollectionContextMenu({
        collection,
        visible: true,
        position: { x: event.clientX, y: event.clientY },
      });
    },
    []
  );

  const handleCloseCollectionContextMenu = useCallback(() => {
    setCollectionContextMenu((prev) => ({ ...prev, visible: false }));
  }, []);

  const resolveCollectionErrorMessage = useCallback(
    (
      error: unknown,
      fallbackKey: "failed_rename_collection" | "failed_delete_collection"
    ) => {
      if (!(error instanceof Error)) return t(fallbackKey);

      if (error.message.includes("game/collection-name-already-in-use")) {
        return t("collection_name_already_in_use", { ns: "sidebar" });
      }

      if (error.message.includes("game/collection-name-required")) {
        return t("collection_name_required", { ns: "sidebar" });
      }

      return t(fallbackKey);
    },
    [t]
  );

  const handleOpenRenameCollectionModal = useCallback(() => {
    const collection = collectionContextMenu.collection;
    if (!collection) return;

    setActiveCollection(collection);
    setCollectionName(collection.name);
    setShowRenameCollectionModal(true);
  }, [collectionContextMenu.collection]);

  const handleCloseRenameCollectionModal = useCallback(() => {
    if (isRenamingCollection) return;

    setShowRenameCollectionModal(false);
    setCollectionName("");
    setActiveCollection(null);
  }, [isRenamingCollection]);

  const handleRenameCollection = useCallback(async () => {
    if (!activeCollection) return;

    const nextName = collectionName.trim();
    if (!nextName) {
      showErrorToast(t("collection_name_required", { ns: "sidebar" }));
      return;
    }

    if (nextName === activeCollection.name.trim()) {
      handleCloseRenameCollectionModal();
      return;
    }

    setIsRenamingCollection(true);

    try {
      await bridge.hydraApi.put(
        `/profile/games/collections/${activeCollection.id}`,
        {
          data: { name: nextName },
          needsAuth: true,
        }
      );

      await loadCollections();
      showSuccessToast(t("collection_renamed"));
      setShowRenameCollectionModal(false);
      setCollectionName("");
      setActiveCollection(null);
    } catch (error) {
      if (!isCollectionNameError(error)) {
        logger.error("Failed to rename collection", error);
      }
      showErrorToast(
        resolveCollectionErrorMessage(error, "failed_rename_collection")
      );
    } finally {
      setIsRenamingCollection(false);
    }
  }, [
    activeCollection,
    collectionName,
    handleCloseRenameCollectionModal,
    loadCollections,
    resolveCollectionErrorMessage,
    showErrorToast,
    showSuccessToast,
    t,
  ]);

  const handleOpenDeleteCollectionModal = useCallback(() => {
    const collection = collectionContextMenu.collection;
    if (!collection) return;

    setActiveCollection(collection);
    setShowDeleteCollectionModal(true);
  }, [collectionContextMenu.collection]);

  const handleCloseDeleteCollectionModal = useCallback(() => {
    if (isDeletingCollection) return;

    setShowDeleteCollectionModal(false);
    setActiveCollection(null);
  }, [isDeletingCollection]);

  const handleDeleteCollection = useCallback(async () => {
    if (!activeCollection) return;

    setIsDeletingCollection(true);

    try {
      await bridge.hydraApi.delete(
        `/profile/games/collections/${activeCollection.id}`,
        { needsAuth: true }
      );

      await Promise.all(
        library
          .filter(
            (game) =>
              game.shop === "custom" &&
              getGameCollectionIds(game).includes(activeCollection.id)
          )
          .map((game) =>
            bridge.assignGameToCollection(
              game.shop,
              game.objectId,
              getGameCollectionIds(game).filter(
                (collectionId) => collectionId !== activeCollection.id
              )
            )
          )
      );

      if (selectedCollectionId === activeCollection.id) {
        handleCollectionSelect(null);
      }

      await Promise.all([loadCollections(), updateLibrary()]);
      showSuccessToast(t("collection_deleted"));
      setShowDeleteCollectionModal(false);
      setActiveCollection(null);
    } catch (error) {
      logger.error("Failed to delete collection", error);
      showErrorToast(
        resolveCollectionErrorMessage(error, "failed_delete_collection")
      );
    } finally {
      setIsDeletingCollection(false);
    }
  }, [
    activeCollection,
    library,
    selectedCollectionId,
    handleCollectionSelect,
    loadCollections,
    updateLibrary,
    showSuccessToast,
    t,
    showErrorToast,
    resolveCollectionErrorMessage,
  ]);

  const collectionContextMenuItems = useMemo(() => {
    const isCollectionActionBusy = isRenamingCollection || isDeletingCollection;

    return [
      {
        id: "rename-collection",
        label: t("rename_collection"),
        icon: <PencilIcon size={16} />,
        onClick: handleOpenRenameCollectionModal,
        disabled: isCollectionActionBusy,
      },
      {
        id: "delete-collection",
        label: t("delete_collection"),
        icon: <TrashIcon size={16} />,
        onClick: handleOpenDeleteCollectionModal,
        danger: true,
        disabled: isCollectionActionBusy,
      },
    ];
  }, [
    handleOpenDeleteCollectionModal,
    handleOpenRenameCollectionModal,
    isDeletingCollection,
    isRenamingCollection,
    t,
  ]);

  const contextValue = useMemo(
    () => ({
      openCollectionContextMenu: handleOpenCollectionContextMenu,
      isCollectionContextMenuOrModalOpen:
        collectionContextMenu.visible ||
        showRenameCollectionModal ||
        showDeleteCollectionModal,
    }),
    [
      handleOpenCollectionContextMenu,
      collectionContextMenu.visible,
      showRenameCollectionModal,
      showDeleteCollectionModal,
    ]
  );

  return (
    <CollectionContextMenuContext.Provider value={contextValue}>
      {children}
      <ContextMenu
        items={collectionContextMenuItems}
        visible={collectionContextMenu.visible}
        position={collectionContextMenu.position}
        onClose={handleCloseCollectionContextMenu}
      />
      <Modal
        visible={showRenameCollectionModal}
        title={t("rename_collection")}
        description={t("rename_collection_description")}
        onClose={handleCloseRenameCollectionModal}
      >
        <div className="collection-context-menu__modal">
          <TextField
            label={t("collection_name", { ns: "sidebar" })}
            placeholder={t("collection_name_placeholder", { ns: "sidebar" })}
            value={collectionName}
            onChange={(event) => setCollectionName(event.target.value)}
            theme="dark"
            disabled={isRenamingCollection}
            maxLength={60}
          />
          <div className="collection-context-menu__modal-actions">
            <Button
              type="button"
              theme="outline"
              onClick={handleCloseRenameCollectionModal}
              disabled={isRenamingCollection}
            >
              {t("cancel", { ns: "sidebar" })}
            </Button>
            <Button
              type="button"
              theme="primary"
              onClick={handleRenameCollection}
              disabled={!collectionName.trim() || isRenamingCollection}
            >
              {isRenamingCollection
                ? t("renaming_collection")
                : t("rename_collection")}
            </Button>
          </div>
        </div>
      </Modal>
      <ConfirmationModal
        visible={showDeleteCollectionModal}
        title={t("delete_collection_title")}
        descriptionText={t("delete_collection_description", {
          collectionName: activeCollection?.name ?? "",
        })}
        onClose={handleCloseDeleteCollectionModal}
        onConfirm={() => {
          void handleDeleteCollection();
        }}
        cancelButtonLabel={t("cancel", { ns: "sidebar" })}
        confirmButtonLabel={t("delete_collection")}
        buttonsIsDisabled={isDeletingCollection}
      />
    </CollectionContextMenuContext.Provider>
  );
}
