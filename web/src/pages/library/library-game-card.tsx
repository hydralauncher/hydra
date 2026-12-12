import { useHeroPrefetch } from "@renderer/hooks/use-hero-prefetch";
import { getGameCatalogueIdentity } from "@shared";
import { LibraryGame } from "@types";
import cn from "classnames";
import { Link } from "react-router";
import { getLibraryPresentationImportSources } from "./library-category";
import {
  useGameCard,
  useCoverPoster,
  isAnimatedCoverCandidate,
  useAppSelector,
  useAnimatedSourceWarmup,
  useCatalogueImage,
} from "@renderer/hooks";
import {
  getCatalogueImageSrcSet,
  pickCatalogueImageUrl,
} from "@renderer/helpers/catalogue-images";
import {
  CLASSICS_PS_PLATFORM_LABELS,
  resolveClassicsBadge,
} from "@renderer/helpers";
import { AchievementProgress, SteamLibraryBadge } from "@renderer/components";
import { GameVisibilityBadge } from "@renderer/components/game-visibility-badge/game-visibility-badge";
import { memo, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  ClockIcon,
  AlertFillIcon,
  KebabHorizontalIcon,
} from "@primer/octicons-react";
import {
  EMULATOR_ICONS,
  RETROARCH_EMULATOR_ICON,
} from "@renderer/helpers/emulator-icons";
import "./library-game-card.scss";
import { logger } from "@renderer/logger";

const COVER_DISPLAY_WIDTH = 300;

interface LibraryGameCardProps {
  game: LibraryGame;
  onContextMenu: (
    game: LibraryGame,
    position: { x: number; y: number }
  ) => void;
  /** Custom order is on: the card drags as a whole, not as a link. */
  isReorderable?: boolean;
}

export const LibraryGameCard = memo(function LibraryGameCard({
  game,
  onContextMenu,
  isReorderable = false,
}: Readonly<LibraryGameCardProps>) {
  const { t } = useTranslation("library");
  const {
    formatPlayTime,
    playTimeInMilliseconds,
    hasPlayTime,
    gamePath,
    handleContextMenuClick,
    handleMenuButtonClick,
  } = useGameCard(game, onContextMenu);

  const userPreferences = useAppSelector(
    (state) => state.userPreferences.value
  );
  const hideBadges = userPreferences?.hideLibraryGameBadges ?? false;
  const hideClassicsBadges =
    userPreferences?.hideLibraryClassicsBadges ?? false;
  const importSources = getLibraryPresentationImportSources(game);
  const showEpicLibraryBadge =
    importSources.epic && !userPreferences?.hideEpicLibraryBadges;
  const showSteamLibraryBadge =
    importSources.steam && !userPreferences?.hideSteamLibraryBadges;
  const hideAchievementProgress =
    userPreferences?.hideLibraryAchievementProgress ?? false;
  const autoplayAnimatedArtwork =
    userPreferences?.autoplayAnimatedArtwork ?? false;

  const hasPickedCover = Boolean(game.selectedArtworkTypes?.includes("grid"));

  const candidates = [
    { url: game.customCoverImageUrl, isChosenCover: true }, // Level 0
    { url: game.coverImageUrl, isChosenCover: hasPickedCover }, // Level 1
    { url: game.libraryImageUrl, isChosenCover: false }, // Level 2
    { url: game.iconUrl, isChosenCover: false }, // Level 3
  ].filter(({ url }) => url && url.trim() !== "");

  const sources = candidates.map(({ url }) => url);

  const [fallbackIndex, setFallbackIndex] = useState(0);
  const [imageError, setImageError] = useState(false);

  const resolveImageSource = (imageUrl: string | null | undefined): string => {
    if (!imageUrl) return "";

    const trimmedImageUrl = imageUrl.trim();
    if (!trimmedImageUrl) return "";

    if (
      trimmedImageUrl.startsWith("http://") ||
      trimmedImageUrl.startsWith("https://") ||
      trimmedImageUrl.startsWith("data:") ||
      trimmedImageUrl.startsWith("blob:")
    ) {
      return trimmedImageUrl;
    }

    if (trimmedImageUrl.startsWith("local:")) {
      const normalizedLocalPath = trimmedImageUrl
        .slice("local:".length)
        .replaceAll("\\", "/");
      return `local:${normalizedLocalPath}`;
    }

    const normalizedPath = trimmedImageUrl.replaceAll("\\", "/");
    if (/^[A-Za-z]:\//.test(normalizedPath) || normalizedPath.startsWith("/")) {
      return `local:${normalizedPath}`;
    }

    return normalizedPath;
  };

  const activeImageSource = resolveImageSource(sources[fallbackIndex]);
  const isChosenCoverActive = Boolean(candidates[fallbackIndex]?.isChosenCover);

  const rawActiveSource = sources[fallbackIndex];
  const catalogueImage = useCatalogueImage(rawActiveSource, game.images);
  const coverVariants = catalogueImage.variants;
  const isAnimatedCover =
    !coverVariants && isAnimatedCoverCandidate(rawActiveSource);
  const coverPoster = useCoverPoster(rawActiveSource, isAnimatedCover);
  const [isCoverHovered, setIsCoverHovered] = useState(false);
  const shouldHoldFrame =
    isAnimatedCover && !isCoverHovered && !autoplayAnimatedArtwork;
  const isAwaitingPoster = shouldHoldFrame && coverPoster === undefined;

  useAnimatedSourceWarmup(
    activeImageSource,
    isAnimatedCover && !autoplayAnimatedArtwork && Boolean(coverPoster)
  );
  const displayImageSource =
    shouldHoldFrame && coverPoster
      ? resolveImageSource(coverPoster)
      : activeImageSource;

  const { label: classicsPlatformLabel } = resolveClassicsBadge(
    game.shop,
    game.platform,
    CLASSICS_PS_PLATFORM_LABELS,
    {
      emulatorIcons: EMULATOR_ICONS,
      retroarchIcon: RETROARCH_EMULATOR_ICON,
    }
  );

  const showPlatformBadge =
    !hideClassicsBadges && Boolean(classicsPlatformLabel);

  const handleImageError = () => {
    if (catalogueImage.markFailed()) return;

    logger.warn(`Image failed to load for ${game.title}`, {
      failedUrl: sources[fallbackIndex],
      level: fallbackIndex,
    });

    if (fallbackIndex < sources.length - 1) {
      setFallbackIndex((prevIndex) => prevIndex + 1);
    } else {
      setImageError(true);
    }
  };

  useEffect(() => {
    setFallbackIndex(0);
    setImageError(false);
  }, [
    game.id,
    game.customCoverImageUrl,
    game.coverImageUrl,
    game.libraryImageUrl,
    game.iconUrl,
  ]);

  const renderCoverMedia = () => {
    // No art, or none of it loads: the title on a plain tile.
    if (imageError || !activeImageSource) {
      return (
        <div className="library-game-card__cover-fallback">
          <span className="library-game-card__cover-fallback-title">
            {game.title}
          </span>
        </div>
      );
    }

    if (isAwaitingPoster) {
      return <div className="library-game-card__cover-placeholder" />;
    }

    if (game.shop === "launchbox" && !isChosenCoverActive) {
      return (
        <div className="library-game-card__classics-cover">
          <img
            src={displayImageSource}
            alt=""
            aria-hidden="true"
            className="library-game-card__classics-backdrop"
            loading="lazy"
            onError={handleImageError}
          />
          <img
            src={displayImageSource}
            alt={game.title}
            className="library-game-card__classics-image"
            loading="lazy"
            onError={handleImageError}
          />
        </div>
      );
    }

    return (
      <img
        src={
          coverVariants
            ? pickCatalogueImageUrl(coverVariants, COVER_DISPLAY_WIDTH)
            : displayImageSource
        }
        srcSet={
          coverVariants ? getCatalogueImageSrcSet(coverVariants) : undefined
        }
        sizes={coverVariants ? `auto, ${COVER_DISPLAY_WIDTH}px` : undefined}
        style={catalogueImage.placeholderStyle}
        alt={game.title}
        className={`library-game-card__game-image ${
          isChosenCoverActive ? "library-game-card__game-image--contain" : ""
        }`}
        loading="lazy"
        decoding="async"
        onLoad={catalogueImage.markLoaded}
        onError={handleImageError}
      />
    );
  };

  const prefetch = useHeroPrefetch(
    getGameCatalogueIdentity(game).shop,
    getGameCatalogueIdentity(game).objectId
  );

  // The actions button is the link's sibling, never inside it.
  return (
    <div
      className="library-game-card"
      onMouseEnter={() => {
        setIsCoverHovered(true);
        prefetch.onMouseEnter();
      }}
      onMouseLeave={() => {
        setIsCoverHovered(false);
        prefetch.onMouseLeave();
      }}
      onContextMenu={handleContextMenuClick}
    >
      <Link
        data-track="game_card"
        to={gamePath}
        className="library-game-card__wrapper"
        draggable={isReorderable ? false : undefined}
      >
        <div
          className={cn("library-game-card__overlay", {
            "library-game-card__overlay--classics":
              game.shop === "launchbox" && !isChosenCoverActive,
            "library-game-card__overlay--no-fade":
              hideAchievementProgress ||
              ((game.achievementCount ?? 0) === 0 &&
                (game.unlockedAchievementCount ?? 0) === 0),
          })}
        >
          <div className="library-game-card__top-section">
            <div className="library-game-card__top-left">
              <GameVisibilityBadge
                isHiddenFromOthers={game.isHiddenFromOthers}
                isConcealed={game.isConcealed}
              />
              {!hideBadges && hasPlayTime && (
                <div className="library-game-card__playtime">
                  {game.hasManuallyUpdatedPlaytime ? (
                    <AlertFillIcon
                      size={11}
                      className="library-game-card__manual-playtime"
                    />
                  ) : (
                    <ClockIcon size={11} />
                  )}
                  <span className="library-game-card__playtime-long">
                    {formatPlayTime(playTimeInMilliseconds)}
                  </span>
                  <span className="library-game-card__playtime-short">
                    {formatPlayTime(playTimeInMilliseconds, true)}
                  </span>
                </div>
              )}
            </div>

            {(showSteamLibraryBadge ||
              showEpicLibraryBadge ||
              showPlatformBadge) && (
              <div className="library-game-card__top-right">
                {(showSteamLibraryBadge || showEpicLibraryBadge) && (
                  <div className="library-game-card__import-badges">
                    {showSteamLibraryBadge && (
                      <SteamLibraryBadge availableShops={game.availableShops} />
                    )}
                    {showEpicLibraryBadge && (
                      <SteamLibraryBadge
                        source="epic"
                        availableShops={game.availableShops}
                      />
                    )}
                  </div>
                )}

                {showPlatformBadge && (
                  <div className="library-game-card__classics-badges">
                    <span className="library-game-card__platform-badge">
                      {classicsPlatformLabel}
                    </span>
                  </div>
                )}
              </div>
            )}
          </div>

          {!hideAchievementProgress &&
            ((game.achievementCount ?? 0) > 0 ||
              (game.unlockedAchievementCount ?? 0) > 0) && (
              <AchievementProgress
                achievementCount={Math.max(
                  game.achievementCount ?? 0,
                  game.unlockedAchievementCount ?? 0
                )}
                unlockedAchievementCount={game.unlockedAchievementCount ?? 0}
                classNamePrefix="library-game-card"
                label={`${game.title} achievements`}
              />
            )}
        </div>

        {renderCoverMedia()}
      </Link>

      <button
        data-track="game_menu"
        type="button"
        className="library-game-card__menu-button"
        aria-haspopup="menu"
        aria-label={`${t("context_menu_options")}: ${game.title}`}
        title={t("context_menu_options")}
        onClick={handleMenuButtonClick}
      >
        <KebabHorizontalIcon size={16} />
      </button>
    </div>
  );
});
