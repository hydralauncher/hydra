import {
  DownloadIcon,
  GearIcon,
  HeartFillIcon,
  HeartIcon,
  LinkIcon,
  PinIcon,
  PinSlashIcon,
  PlusCircleIcon,
} from "@primer/octicons-react";
import { Button } from "@renderer/components";
import { useLibrary, useToast, useUserDetails } from "@renderer/hooks";
import { useContext, useState } from "react";
import { useTranslation } from "react-i18next";
import { gameDetailsContext } from "@renderer/context";
import { logger } from "@renderer/logger";
import { applyLibraryGroupAction } from "@shared";

import "./hero-panel-actions.scss";

import { bridge } from "@renderer/platform";

/**
 * The browser cannot install or launch games, so the main action opens the
 * download options as links. Library actions go through Hydra Cloud.
 */
export function HeroPanelActions() {
  const [busy, setBusy] = useState(false);

  const { userDetails } = useUserDetails();

  const {
    game,
    presentation,
    repacks,
    shop,
    objectId,
    gameTitle,
    shopDetails,
    setShowGameOptionsModal,
    setGameOptionsInitialCategory,
    setShowRepacksModal,
    updateGame,
  } = useContext(gameDetailsContext);

  const { updateLibrary } = useLibrary();
  const { showSuccessToast, showErrorToast } = useToast();
  const { t } = useTranslation("game_details");

  const addGameToLibrary = async () => {
    setBusy(true);
    try {
      await bridge.addGameToLibrary(
        shop,
        objectId!,
        gameTitle,
        shopDetails?.platform ?? null
      );
      await Promise.all([updateLibrary(), updateGame()]);
    } catch (error) {
      logger.error("Failed to add game to library", error);
      showErrorToast(t("failed_update_favorites"));
    } finally {
      setBusy(false);
    }
  };

  const toggleGameFavorite = async () => {
    if (!game) return;
    setBusy(true);
    const favorite = presentation?.favorite ?? game.favorite;
    try {
      await applyLibraryGroupAction(
        presentation?.members ?? [game],
        (member) =>
          favorite
            ? bridge.removeGameFromFavorites(member.shop, member.objectId)
            : bridge.addGameToFavorites(member.shop, member.objectId)
      );
      showSuccessToast(
        t(favorite ? "game_removed_from_favorites" : "game_added_to_favorites")
      );
    } catch (error) {
      logger.error("Failed to toggle favorite", error);
      showErrorToast(t("failed_update_favorites"));
    } finally {
      await Promise.all([updateLibrary(), updateGame()]);
      setBusy(false);
    }
  };

  const toggleGamePinned = async () => {
    if (!game) return;
    setBusy(true);
    const pinned = presentation?.isPinned ?? game.isPinned;
    try {
      await applyLibraryGroupAction(presentation?.members ?? [game], (member) =>
        bridge.toggleGamePin(member.shop, member.objectId, !pinned)
      );
      showSuccessToast(
        t(pinned ? "game_removed_from_pinned" : "game_added_to_pinned")
      );
    } catch (error) {
      logger.error("Failed to toggle pin", error);
      showErrorToast(t("failed_update_pinned"));
    } finally {
      await Promise.all([updateLibrary(), updateGame()]);
      setBusy(false);
    }
  };

  // The address bar holds the canonical game URL (CanonicalGamePath).
  const copyGameLink = async () => {
    await bridge.clipboard.writeText(window.location.href);
    showSuccessToast(t("link_copied"));
  };

  const downloadOptionsButton = (
    <Button
      data-track="download_options"
      onClick={() => setShowRepacksModal(true)}
      theme="outline"
      className={`hero-panel-actions__action ${
        repacks.length === 0 ? "hero-panel-actions__action--disabled" : ""
      }`}
    >
      <DownloadIcon />
      {t("open_download_options")}
    </Button>
  );

  const copyLinkButton = (
    <Button
      data-track="game_copy_link"
      onClick={copyGameLink}
      theme="outline"
      className="hero-panel-actions__action"
      aria-label={t("copy_link")}
      tooltip={t("copy_link")}
      tooltipInPortal
    >
      <LinkIcon />
    </Button>
  );

  if (!game) {
    const canAddToLibrary = Boolean(userDetails) && shop !== "custom";
    const hasPrimaryActions = canAddToLibrary || repacks.length > 0;

    return (
      <div className="hero-panel-actions__container">
        {hasPrimaryActions && (
          <div className="hero-panel-actions__group hero-panel-actions__group--primary">
            {canAddToLibrary && (
              <Button
                data-track="add_to_library"
                theme="outline"
                disabled={busy}
                onClick={addGameToLibrary}
                className="hero-panel-actions__action"
              >
                <PlusCircleIcon />
                {t("add_to_library")}
              </Button>
            )}
            {repacks.length > 0 && downloadOptionsButton}
          </div>
        )}
        <div className="hero-panel-actions__group">{copyLinkButton}</div>
      </div>
    );
  }

  const isFavorite = presentation?.favorite ?? game.favorite;
  const isPinned = presentation?.isPinned ?? game.isPinned;

  return (
    <div className="hero-panel-actions__container">
      <div className="hero-panel-actions__group hero-panel-actions__group--primary">
        {downloadOptionsButton}
      </div>
      <div className="hero-panel-actions__separator" />
      <div className="hero-panel-actions__group">
        <Button
          data-track="game_favorite"
          onClick={toggleGameFavorite}
          theme="outline"
          disabled={busy}
          className="hero-panel-actions__action"
          aria-label={t(
            isFavorite ? "remove_from_favorites" : "add_to_favorites"
          )}
          aria-pressed={Boolean(isFavorite)}
        >
          {isFavorite ? <HeartFillIcon /> : <HeartIcon />}
        </Button>

        {userDetails && game.shop !== "custom" && (
          <Button
            data-track="game_pin"
            onClick={toggleGamePinned}
            theme="outline"
            disabled={busy}
            className="hero-panel-actions__action"
            aria-label={t(isPinned ? "unpin_game" : "pin_game")}
            aria-pressed={Boolean(isPinned)}
          >
            {isPinned ? <PinSlashIcon /> : <PinIcon />}
          </Button>
        )}

        {copyLinkButton}

        <Button
          data-track="game_options"
          onClick={() => {
            setGameOptionsInitialCategory("danger_zone");
            setShowGameOptionsModal(true);
          }}
          theme="outline"
          disabled={busy}
          className="hero-panel-actions__action"
        >
          <GearIcon />
          {t("options")}
        </Button>
      </div>
    </div>
  );
}
