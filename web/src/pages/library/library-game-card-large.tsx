import { useHeroPrefetch } from "@renderer/hooks/use-hero-prefetch";
import { getGameCatalogueIdentity } from "@shared";
import cn from "classnames";
import { Link } from "react-router";
import { getLibraryPresentationImportSources } from "./library-category";

import { LibraryGame } from "@types";
import {
  isAnimatedCoverCandidate,
  useAppSelector,
  useCoverPoster,
  useGameCard,
  useAnimatedSourceWarmup,
  useCatalogueImage,
  useViewportCatalogueImageUrl,
} from "@renderer/hooks";
import {
  getCatalogueImageDensitySrcSet,
  pickCatalogueImageUrl,
} from "@renderer/helpers/catalogue-images";
import {
  CLASSICS_PS_PLATFORM_LABELS,
  resolveClassicsBadge,
} from "@renderer/helpers";
import { AchievementProgress, SteamLibraryBadge } from "@renderer/components";
import { GameVisibilityBadge } from "@renderer/components/game-visibility-badge/game-visibility-badge";
import {
  ClockIcon,
  AlertFillIcon,
  KebabHorizontalIcon,
} from "@primer/octicons-react";
import { memo, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  EMULATOR_ICONS,
  RETROARCH_EMULATOR_ICON,
} from "@renderer/helpers/emulator-icons";
import "./library-game-card-large.scss";

import { bridge } from "@renderer/platform";
// Cards scrolled past or remounted within this window never load, keeping scroll bursts off the API.
const ACHIEVEMENT_PROGRESS_SETTLE_MS = 250;
const LOGO_DISPLAY_WIDTH = 400;

interface LibraryGameCardLargeProps {
  game: LibraryGame;
  onContextMenu: (
    game: LibraryGame,
    position: { x: number; y: number }
  ) => void;
  /** Custom order is on: the card drags as a whole, not as a link. */
  isReorderable?: boolean;
}

const normalizePathForCss = (url: string | null | undefined): string => {
  if (!url) return "";
  return url.replaceAll("\\", "/");
};

export const LibraryGameCardLarge = memo(function LibraryGameCardLarge({
  game,
  onContextMenu,
  isReorderable = false,
}: Readonly<LibraryGameCardLargeProps>) {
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

  const [isCoverHovered, setIsCoverHovered] = useState(false);

  const isClassics = game.shop === "launchbox";

  const heroCandidates = useMemo(() => {
    const isSelectedHero = Boolean(game.selectedArtworkTypes?.includes("hero"));
    const isSelectedGrid = Boolean(game.selectedArtworkTypes?.includes("grid"));

    const candidates: { url: string | null | undefined; isChosen: boolean }[] =
      [
        { url: game.customHeroImageUrl, isChosen: true },
        { url: game.libraryHeroImageUrl, isChosen: isSelectedHero },
      ];

    if (!isClassics) {
      candidates.push(
        { url: game.customCoverImageUrl, isChosen: true },
        { url: game.coverImageUrl, isChosen: isSelectedGrid }
      );
    }

    candidates.push(
      { url: game.libraryImageUrl, isChosen: false },
      { url: game.iconUrl, isChosen: false }
    );

    return candidates.filter(
      (candidate): candidate is { url: string; isChosen: boolean } =>
        Boolean(candidate.url && candidate.url.trim() !== "")
    );
  }, [game, isClassics]);

  const heroSources = useMemo(
    () => heroCandidates.map((candidate) => candidate.url),
    [heroCandidates]
  );

  const [heroIndex, setHeroIndex] = useState(0);

  const [unlockedAchievementsCount, setUnlockedAchievementsCount] = useState(
    game.unlockedAchievementCount ?? 0
  );
  const [totalAchievementsCount, setTotalAchievementsCount] = useState(
    game.achievementCount ?? 0
  );
  const hasStoreUnion =
    "availableShops" in game &&
    Array.isArray(game.availableShops) &&
    game.availableShops.includes("steam") &&
    game.availableShops.includes("epic");

  const achievementMembersKey =
    "members" in game && Array.isArray(game.members)
      ? JSON.stringify(
          (game.members as LibraryGame[])
            .map((member) => [
              member.shop,
              member.objectId,
              member.achievementCount,
              member.unlockedAchievementCount,
            ])
            .sort((a, b) => JSON.stringify(a).localeCompare(JSON.stringify(b)))
        )
      : "";

  useEffect(() => {
    setHeroIndex(0);
  }, [
    game.objectId,
    game.customHeroImageUrl,
    game.libraryHeroImageUrl,
    game.customCoverImageUrl,
    game.coverImageUrl,
    game.libraryImageUrl,
    game.iconUrl,
  ]);

  const achievementGameKey = `${game.shop}:${game.objectId}`;
  const previousAchievementGameKey = useRef(achievementGameKey);

  useEffect(() => {
    const gameChanged =
      previousAchievementGameKey.current !== achievementGameKey;
    previousAchievementGameKey.current = achievementGameKey;
    const needsCatalogueTotal =
      game.shop === "epic" &&
      (game.achievementCount ?? 0) <= 0 &&
      game.catalogueGame?.shop === "steam";
    if (gameChanged || (!hasStoreUnion && !needsCatalogueTotal)) {
      setTotalAchievementsCount(game.achievementCount ?? 0);
      setUnlockedAchievementsCount(game.unlockedAchievementCount ?? 0);
    }
    if (
      game.unlockedAchievementCount != null &&
      !hasStoreUnion &&
      !needsCatalogueTotal
    ) {
      setUnlockedAchievementsCount(game.unlockedAchievementCount);
      return;
    }

    if (
      (game.achievementCount ?? 0) <= 0 &&
      !hasStoreUnion &&
      !needsCatalogueTotal
    )
      return;

    let isStale = false;

    const timer = setTimeout(() => {
      bridge
        .getUnlockedAchievements(game.objectId, game.shop)
        .then((achievements) => {
          if (isStale) return;
          // An empty legacy fallback cannot distinguish unavailable definitions
          // from an authoritative empty catalogue. Preserve known grouped totals.
          if (
            (hasStoreUnion || needsCatalogueTotal) &&
            achievements.length === 0
          )
            return;
          setUnlockedAchievementsCount(
            achievements.filter((a) => a.unlocked).length
          );
          // Both counts must describe the returned list, including a one-store fallback.
          setTotalAchievementsCount(achievements.length);
        })
        .catch(() => void 0);
    }, ACHIEVEMENT_PROGRESS_SETTLE_MS);

    return () => {
      isStale = true;
      clearTimeout(timer);
    };
  }, [
    game.achievementCount,
    game.catalogueGame?.shop,
    game.catalogueGame?.objectId,
    game.objectId,
    game.shop,
    game.unlockedAchievementCount,
    hasStoreUnion,
    achievementMembersKey,
    achievementGameKey,
  ]);

  const rawHeroSource = heroSources[heroIndex];
  const heroImage = useCatalogueImage(rawHeroSource, game.images);
  const heroVariantUrl = useViewportCatalogueImageUrl(heroImage.variants);
  const { markLoaded: markHeroLoaded, markFailed: markHeroFailed } = heroImage;

  useEffect(() => {
    const currentUrl = heroVariantUrl ?? heroSources[heroIndex];
    if (!currentUrl) return;

    const img = new Image();
    img.src = normalizePathForCss(currentUrl);

    img.onload = markHeroLoaded;
    img.onerror = () => {
      if (markHeroFailed()) return;
      if (heroIndex < heroSources.length - 1) {
        setHeroIndex((prev) => prev + 1);
      }
    };

    return () => {
      img.onload = null;
      img.onerror = null;
    };
  }, [heroIndex, heroSources, heroVariantUrl, markHeroLoaded, markHeroFailed]);

  const isAnimatedHero =
    !heroImage.variants && isAnimatedCoverCandidate(rawHeroSource);
  const heroPoster = useCoverPoster(rawHeroSource, isAnimatedHero);
  const shouldHoldHeroFrame =
    isAnimatedHero && !isCoverHovered && !autoplayAnimatedArtwork;
  const isAwaitingHeroPoster = shouldHoldHeroFrame && heroPoster === undefined;

  useAnimatedSourceWarmup(
    normalizePathForCss(rawHeroSource),
    isAnimatedHero && !autoplayAnimatedArtwork && Boolean(heroPoster)
  );

  let displayHeroSource: string | null | undefined =
    heroVariantUrl ?? rawHeroSource;
  if (isAwaitingHeroPoster) {
    displayHeroSource = undefined;
  } else if (shouldHoldHeroFrame && heroPoster) {
    displayHeroSource = heroPoster;
  }

  const activeHeroCandidate = heroCandidates[heroIndex];
  const isActiveHeroChosen = activeHeroCandidate?.isChosen ?? false;
  const renderClassicsBlurred = isClassics && !isActiveHeroChosen;

  const usesAnimatedHeroLayer = isAnimatedHero && !renderClassicsBlurred;

  const animatedHeroSource = usesAnimatedHeroLayer
    ? normalizePathForCss(displayHeroSource)
    : "";

  const heroPlaceholder = heroImage.isLoaded ? null : heroImage.placeholder;
  const backgroundStyle = useMemo(
    () =>
      !usesAnimatedHeroLayer && displayHeroSource
        ? {
            backgroundImage: [displayHeroSource, heroPlaceholder]
              .filter(Boolean)
              .map((url) => `url("${normalizePathForCss(url)}")`)
              .join(", "),
          }
        : {},
    [usesAnimatedHeroLayer, displayHeroSource, heroPlaceholder]
  );

  const classicsForegroundUrl = useMemo(() => {
    if (!renderClassicsBlurred || !activeHeroCandidate) return null;

    return normalizePathForCss(displayHeroSource);
  }, [renderClassicsBlurred, activeHeroCandidate, displayHeroSource]);

  const logoImage = game.customLogoImageUrl ?? game.logoImageUrl;
  const logoCatalogueImage = useCatalogueImage(logoImage, game.images);
  const logoVariants = logoCatalogueImage.variants;
  // A logo that fails for good falls back to the title text.
  const [failedLogoImage, setFailedLogoImage] = useState<string | null>(null);
  const showLogo = Boolean(logoImage) && failedLogoImage !== logoImage;

  const { label: classicsPlatformLabel } = resolveClassicsBadge(
    game.shop,
    game.platform,
    CLASSICS_PS_PLATFORM_LABELS,
    {
      emulatorIcons: EMULATOR_ICONS,
      retroarchIcon: RETROARCH_EMULATOR_ICON,
    }
  );

  const prefetch = useHeroPrefetch(
    getGameCatalogueIdentity(game).shop,
    getGameCatalogueIdentity(game).objectId
  );

  // The actions button is the link's sibling, never inside it.
  return (
    <div
      className={cn("library-game-card-large", {
        "library-game-card-large--classics": renderClassicsBlurred,
      })}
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
        className="library-game-card-large__link"
        draggable={isReorderable ? false : undefined}
      >
        <div
          className="library-game-card-large__background"
          style={backgroundStyle}
        />
        {usesAnimatedHeroLayer && animatedHeroSource && (
          <img
            src={animatedHeroSource}
            alt=""
            aria-hidden="true"
            className="library-game-card-large__animated-hero"
          />
        )}
        {classicsForegroundUrl && (
          <img
            src={classicsForegroundUrl}
            alt={game.title}
            className="library-game-card-large__classics-foreground"
            loading="lazy"
          />
        )}
        {!hideAchievementProgress &&
          (totalAchievementsCount > 0 || unlockedAchievementsCount > 0) && (
            <div className="library-game-card-large__gradient" />
          )}

        <div className="library-game-card-large__overlay">
          <div className="library-game-card-large__top-section">
            <div className="library-game-card-large__top-right">
              <GameVisibilityBadge
                variant="large"
                isHiddenFromOthers={game.isHiddenFromOthers}
                isConcealed={game.isConcealed}
              />
              {!hideBadges && hasPlayTime && (
                <div className="library-game-card-large__playtime">
                  {game.hasManuallyUpdatedPlaytime ? (
                    <AlertFillIcon
                      size={11}
                      className="library-game-card-large__manual-playtime"
                    />
                  ) : (
                    <ClockIcon size={11} />
                  )}
                  <span className="library-game-card-large__playtime-text">
                    {formatPlayTime(playTimeInMilliseconds)}
                  </span>
                </div>
              )}
              {(showSteamLibraryBadge || showEpicLibraryBadge) && (
                <div className="library-game-card-large__import-badges">
                  {showSteamLibraryBadge && (
                    <SteamLibraryBadge
                      variant="large"
                      availableShops={game.availableShops}
                    />
                  )}
                  {showEpicLibraryBadge && (
                    <SteamLibraryBadge
                      source="epic"
                      variant="large"
                      availableShops={game.availableShops}
                    />
                  )}
                </div>
              )}

              {!hideClassicsBadges && classicsPlatformLabel && (
                <div className="library-game-card-large__classics-badges">
                  <span className="library-game-card-large__platform-badge">
                    {classicsPlatformLabel}
                  </span>
                </div>
              )}
            </div>
          </div>

          <div className="library-game-card-large__logo-container">
            {showLogo ? (
              <img
                src={
                  logoVariants
                    ? pickCatalogueImageUrl(logoVariants, LOGO_DISPLAY_WIDTH)
                    : (logoImage ?? undefined)
                }
                srcSet={
                  logoVariants
                    ? getCatalogueImageDensitySrcSet(
                        logoVariants,
                        LOGO_DISPLAY_WIDTH
                      )
                    : undefined
                }
                alt={game.title}
                className="library-game-card-large__logo"
                onError={() => {
                  if (!logoCatalogueImage.markFailed()) {
                    setFailedLogoImage(logoImage ?? null);
                  }
                }}
              />
            ) : (
              <h3 className="library-game-card-large__title">{game.title}</h3>
            )}
          </div>

          <div className="library-game-card-large__info-bar">
            {!hideAchievementProgress &&
              (totalAchievementsCount > 0 || unlockedAchievementsCount > 0) && (
                <AchievementProgress
                  achievementCount={Math.max(
                    totalAchievementsCount,
                    unlockedAchievementsCount
                  )}
                  unlockedAchievementCount={unlockedAchievementsCount}
                  classNamePrefix="library-game-card-large"
                  label={`${game.title} achievements`}
                  trophyIconSize={14}
                />
              )}
          </div>
        </div>
      </Link>

      <button
        data-track="game_menu"
        type="button"
        className="library-game-card-large__menu-button"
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
