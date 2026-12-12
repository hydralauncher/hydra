import { useContext, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { AlertIcon } from "@primer/octicons-react";

import { Modal } from "@renderer/components";
import { applyLibraryGroupAction } from "@shared";
import type { LibraryGame } from "@types";
import {
  useGameCollections,
  useLibrary,
  useLibraryGamePresentation,
  useToast,
} from "@renderer/hooks";
import { logger } from "@renderer/logger";
import { gameDetailsContext } from "@renderer/context";

import { RemoveGameFromLibraryModal } from "./remove-from-library-modal";
import { GameOptionsSidebar } from "./game-options-modal/sidebar";
import { DangerZoneSection } from "./game-options-modal/danger-zone-section";
import type { GameSettingsCategoryId } from "./game-options-modal/types";
import "./game-options-modal.scss";

import { bridge } from "@renderer/platform";

export interface GameOptionsModalProps {
  visible: boolean;
  game: LibraryGame;
  onClose: () => void;
  onNavigateHome?: () => void;
  initialCategory?: GameSettingsCategoryId;
}

/**
 * The browser keeps only the options that live in the account: the desktop
 * categories (executable, launch options, Wine/Proton, shortcuts, cloud
 * saves, downloads, artwork files, playtime edits) need the local install.
 */
export function GameOptionsModal({
  visible,
  game,
  onClose,
  onNavigateHome,
}: Readonly<GameOptionsModalProps>) {
  const { t } = useTranslation("game_details");
  const { showErrorToast } = useToast();
  const { updateLibrary } = useLibrary();
  const { loadCollections } = useGameCollections();
  const presentation = useLibraryGamePresentation(game, game);
  const { refreshGameDetails } = useContext(gameDetailsContext);

  const [showRemoveGameModal, setShowRemoveGameModal] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [selectedCategory, setSelectedCategory] =
    useState<GameSettingsCategoryId>("danger_zone");

  useEffect(() => {
    if (visible) setSelectedCategory("danger_zone");
  }, [visible]);

  const categories = useMemo(
    () => [
      {
        id: "danger_zone" as const,
        label: t("settings_category_danger_zone"),
        icon: <AlertIcon size={16} />,
      },
    ],
    [t]
  );

  const handleRemoveGameFromLibrary = async () => {
    setDeleting(true);
    try {
      await applyLibraryGroupAction(presentation?.members ?? [game], (member) =>
        bridge.removeGameFromLibrary(member.shop, member.objectId)
      );
      onClose();
      if (onNavigateHome && game.shop === "custom") onNavigateHome();
    } catch (error) {
      logger.error("Failed to remove catalogue game from library", error);
      showErrorToast(t("failed_remove_from_library"));
    } finally {
      setDeleting(false);
      await Promise.allSettled([
        refreshGameDetails(),
        updateLibrary(),
        loadCollections(),
      ]);
    }
  };

  return (
    <>
      <RemoveGameFromLibraryModal
        visible={showRemoveGameModal}
        onClose={() => setShowRemoveGameModal(false)}
        removeGameFromLibrary={handleRemoveGameFromLibrary}
        game={game}
      />
      <Modal
        visible={visible}
        title={presentation?.title ?? game.title}
        onClose={onClose}
        large={true}
        noContentPadding
      >
        <div className="game-options-modal__container">
          <GameOptionsSidebar
            categories={categories}
            selectedCategory={selectedCategory}
            onSelectCategory={setSelectedCategory}
          />
          <div className="game-options-modal__panel">
            {selectedCategory === "danger_zone" && (
              <DangerZoneSection
                game={game}
                deleting={deleting}
                onOpenRemoveFromLibrary={() => setShowRemoveGameModal(true)}
              />
            )}
          </div>
        </div>
      </Modal>
    </>
  );
}
