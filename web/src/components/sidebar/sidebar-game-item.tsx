import { useHeroPrefetch } from "@renderer/hooks/use-hero-prefetch";
import SteamLogo from "@renderer/assets/steam-logo.svg?react";
import EpicLogo from "@renderer/assets/epic-integration-logo.svg?react";
import { LibraryGame } from "@types";
import {
  buildGameBasePath,
  getGameCatalogueIdentity,
  getLibraryOperationalGame,
  isGamePath,
} from "@shared";
import cn from "classnames";
import { Link, useLocation } from "react-router";
import { memo, useEffect, useState } from "react";
import { GameContextMenu, SteamLibraryBadge } from "..";
import { HeartFillIcon } from "@primer/octicons-react";
import { useAppSelector } from "@renderer/hooks";
import { useCollectionContextMenu } from "@renderer/context";
import { getLibraryPresentationBadgeSource } from "@renderer/pages/library/library-category";
import { buildGameDetailsPath } from "@renderer/helpers";

const FAILED_ICON_RETRY_MS = 60_000;

interface SidebarGameItemProps {
  game: LibraryGame;
  getGameTitle: (game: LibraryGame) => string;
}

export const SidebarGameItem = memo(function SidebarGameItem({
  game,
  getGameTitle,
}: Readonly<SidebarGameItemProps>) {
  const location = useLocation();
  const userPreferences = useAppSelector(
    (state) => state.userPreferences.value
  );
  const { openCollectionContextMenu } = useCollectionContextMenu();
  const [contextMenu, setContextMenu] = useState<{
    visible: boolean;
    position: { x: number; y: number };
  }>({ visible: false, position: { x: 0, y: 0 } });

  const handleContextMenu = (event: React.MouseEvent) => {
    event.preventDefault();
    event.stopPropagation();

    setContextMenu({
      visible: true,
      position: { x: event.clientX, y: event.clientY },
    });
  };

  const handleCloseContextMenu = () => {
    setContextMenu({ visible: false, position: { x: 0, y: 0 } });
  };

  const isCustomGame = game.shop === "custom";
  const catalogueIdentity = getGameCatalogueIdentity(game);
  const prefetch = useHeroPrefetch(
    catalogueIdentity.shop,
    catalogueIdentity.objectId
  );
  const badgeSource = getLibraryPresentationBadgeSource(game);
  const gamePath = buildGameDetailsPath({ ...game, ...catalogueIdentity });
  // Highlighted on the game and its sub-pages (achievements), but only the
  // game page itself is "current": from achievements the link goes back.
  const isInGame = isGamePath(location.pathname, catalogueIdentity);
  const isOnGamePage =
    isInGame &&
    /^(\/[^/]+)?$/.test(
      location.pathname.slice(buildGameBasePath(catalogueIdentity).length)
    );
  const sidebarIcon = isCustomGame
    ? game.libraryImageUrl || game.iconUrl
    : game.customIconUrl || game.iconUrl;
  const [failedIcon, setFailedIcon] = useState<string | null>(null);
  useEffect(() => setFailedIcon(null), [sidebarIcon]);
  useEffect(() => {
    if (!failedIcon) return;
    const retry = window.setTimeout(
      () => setFailedIcon(null),
      FAILED_ICON_RETRY_MS
    );
    return () => window.clearTimeout(retry);
  }, [failedIcon]);

  // Determine fallback icon based on game type
  const getFallbackIcon = () => {
    if (isCustomGame) {
      return null;
    }
    if (game.shop === "epic") {
      return <EpicLogo className="sidebar__game-icon" />;
    }
    return <SteamLogo className="sidebar__game-icon" />;
  };

  return (
    <>
      <li
        className={cn("sidebar__menu-item", {
          "sidebar__menu-item--muted": game.download?.status === "removed",
        })}
      >
        <Link
          data-track="sidebar_game"
          to={gamePath}
          className={cn("sidebar__menu-item-button", {
            "sidebar__menu-item-button--active": isInGame,
          })}
          aria-current={isOnGamePage ? "page" : undefined}
          // The tooltip names the game on the rail, where only the icon shows.
          title={getGameTitle(game)}
          onClick={(event) => {
            // Already on this game (maybe under its canonical slug). New-tab
            // clicks still go through.
            const opensElsewhere =
              event.ctrlKey || event.metaKey || event.shiftKey;
            if (isOnGamePage && !opensElsewhere) event.preventDefault();
          }}
          onContextMenu={handleContextMenu}
          onMouseEnter={prefetch.onMouseEnter}
          onMouseLeave={prefetch.onMouseLeave}
        >
          <span className="sidebar__game-icon-container">
            {sidebarIcon && sidebarIcon !== failedIcon ? (
              <img
                className="sidebar__game-icon"
                src={sidebarIcon}
                alt=""
                loading="lazy"
                onError={() => setFailedIcon(sidebarIcon)}
              />
            ) : (
              getFallbackIcon()
            )}
            {badgeSource === "epic" &&
              !userPreferences?.hideEpicLibraryBadges && (
                <SteamLibraryBadge
                  source="epic"
                  variant="sidebar"
                  availableShops={game.availableShops}
                  hasActiveSteamImport={game.hasActiveSteamImport}
                  hasActiveEpicImport={game.hasActiveEpicImport}
                />
              )}
            {badgeSource === "steam" &&
              !userPreferences?.hideSteamLibraryBadges && (
                <SteamLibraryBadge
                  variant="sidebar"
                  availableShops={game.availableShops}
                  hasActiveSteamImport={game.hasActiveSteamImport}
                  hasActiveEpicImport={game.hasActiveEpicImport}
                />
              )}
          </span>

          <span className="sidebar__menu-item-button-label">
            {getGameTitle(game)}
          </span>

          {userPreferences?.enableNewDownloadOptionsBadges !== false &&
            (game.newDownloadOptionsCount ?? 0) > 0 && (
              <span className="sidebar__game-badge">
                +{game.newDownloadOptionsCount}
              </span>
            )}

          {game.favorite && (
            <HeartFillIcon size={12} className="sidebar__game-favorite-icon" />
          )}
        </Link>
      </li>

      <GameContextMenu
        game={getLibraryOperationalGame(game)}
        visible={contextMenu.visible}
        position={contextMenu.position}
        onClose={handleCloseContextMenu}
        onCollectionContextMenu={openCollectionContextMenu}
      />
    </>
  );
});
