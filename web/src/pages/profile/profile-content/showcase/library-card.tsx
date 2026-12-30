import { memo } from "react";
import type { MouseEvent, ReactNode } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import {
  AlertFillIcon,
  CheckIcon,
  ClockIcon,
  KebabHorizontalIcon,
  LockIcon,
  PinIcon,
  PlusIcon,
  TrophyIcon,
} from "@primer/octicons-react";
import { VerticalCoverCard } from "@renderer/components";
import {
  buildGameAchievementPath,
  buildGameDetailsPath,
} from "@renderer/helpers";
import { useFormat } from "@renderer/hooks";
import {
  getCompletionPercent,
  isLibraryGameCompleted,
  type ProfileLibraryGame,
} from "./library-model";
import type { LibraryAddition } from "./use-library-additions";
import { usePlaytimeLabel } from "./use-playtime-label";
import "./library-card.scss";

export interface LibraryMenuPosition {
  x: number;
  y: number;
}

interface LibraryCardProps {
  game: ProfileLibraryGame;
  profileUserId: string;
  hasAchievements: boolean;
  isMe: boolean;
  addition: LibraryAddition;
  onOpenMenu: (
    game: ProfileLibraryGame,
    position: LibraryMenuPosition,
    opener: HTMLElement,
    isKeyboard: boolean
  ) => void;
  onToggleAddition: (game: ProfileLibraryGame) => void;
}

const MENU_OFFSET = 6;

export const LibraryCard = memo(function LibraryCard({
  game,
  profileUserId,
  hasAchievements,
  isMe,
  addition,
  onOpenMenu,
  onToggleAddition,
}: Readonly<LibraryCardProps>) {
  const { t } = useTranslation(["user_profile", "library", "screenshots"]);
  const { formatNumber } = useFormat();
  const formatPlaytime = usePlaytimeLabel();

  const showsAchievements = hasAchievements && game.achievementCount > 0;
  const isCompleted = showsAchievements && isLibraryGameCompleted(game);
  const percent = getCompletionPercent(game);
  const isCustomGame = game.shop === "custom";
  const canOpen = isMe || !isCustomGame;
  const path = showsAchievements
    ? buildGameAchievementPath({ ...game }, { userId: profileUserId })
    : buildGameDetailsPath(game);

  const handleContextMenu = (event: MouseEvent<HTMLElement>) => {
    if (!isMe) return;
    event.preventDefault();
    event.stopPropagation();
    onOpenMenu(
      game,
      { x: event.clientX, y: event.clientY },
      event.currentTarget,
      event.button !== 2
    );
  };

  const handleMenuButtonClick = (event: MouseEvent<HTMLButtonElement>) => {
    const { left, bottom } = event.currentTarget.getBoundingClientRect();
    onOpenMenu(
      game,
      { x: left, y: bottom + MENU_OFFSET },
      event.currentTarget,
      event.detail === 0
    );
  };

  let badge: ReactNode = null;
  if (game.isHiddenFromOthers) {
    const label = t("hidden_from_others_tooltip", { ns: "library" });
    badge = (
      <span
        className="library-card__badge"
        role="img"
        title={label}
        aria-label={label}
      >
        <LockIcon size={14} />
      </span>
    );
  } else if (game.isPinned) {
    badge = (
      <span
        className="library-card__badge"
        role="img"
        title={t("pinned")}
        aria-label={t("pinned")}
      >
        <PinIcon size={14} />
      </span>
    );
  }

  const isInLibrary = addition !== "none";
  const additionLabel = t(
    isInLibrary ? "in_your_library" : "add_to_your_library"
  );
  const menuLabel = t("item_options", { name: game.title });

  return (
    <div className="library-card">
      <div className="library-card__top">
        <VerticalCoverCard
          to={canOpen ? path : undefined}
          gameTitle={game.title}
          coverImageUrls={[game.customLibraryImageUrl, game.coverImageUrl]}
          catalogueImages={game.images}
          classicsCoverUrl={
            game.shop === "launchbox" &&
            game.customLibraryImageUrl?.trim() !== game.coverImageUrl?.trim()
              ? game.coverImageUrl
              : undefined
          }
          showTitleTooltip={false}
          className={cn("library-card__cover", {
            "library-card__cover--completed": isCompleted,
          })}
          onContextMenu={handleContextMenu}
        >
          <span className="library-card__missing" aria-hidden="true">
            <span>{game.title}</span>
          </span>
          {(isCustomGame || badge) && (
            <span className="library-card__badges">
              {isCustomGame && (
                <span className="library-card__badge library-card__badge--text">
                  {t("custom_game_tag", { ns: "screenshots" })}
                </span>
              )}
              {badge}
            </span>
          )}
          {showsAchievements && (
            <span className="library-card__progress">
              {isCompleted ? (
                <span className="library-card__plate">
                  <TrophyIcon size={11} />
                  <span>100%</span>
                </span>
              ) : (
                <>
                  <span className="library-card__track">
                    <span
                      className="library-card__bar"
                      style={{ width: `${percent}%` }}
                    />
                  </span>
                  <span className="library-card__percent">{percent}%</span>
                </>
              )}
            </span>
          )}
        </VerticalCoverCard>

        {isMe && (
          <button
            type="button"
            className="library-card__action"
            data-track="game_menu"
            title={menuLabel}
            aria-label={menuLabel}
            aria-haspopup="menu"
            onClick={handleMenuButtonClick}
          >
            <KebabHorizontalIcon size={16} />
          </button>
        )}
        {!isMe && !isCustomGame && (
          <button
            type="button"
            className={cn("library-card__action", {
              "library-card__action--on": isInLibrary,
              "library-card__action--added": addition === "added",
              "library-card__action--owned": addition === "owned",
            })}
            data-track="add_to_library"
            title={additionLabel}
            aria-label={`${additionLabel}: ${game.title}`}
            aria-disabled={addition === "owned"}
            onClick={() => onToggleAddition(game)}
          >
            {isInLibrary ? <CheckIcon size={16} /> : <PlusIcon size={16} />}
          </button>
        )}
      </div>

      <div className="library-card__text">
        <span className="library-card__title" title={game.title}>
          {game.title}
        </span>
        <span className="library-card__stats">
          <span className="library-card__stat">
            <ClockIcon size={12} />
            {formatPlaytime(game.playTimeInSeconds)}
            {game.hasManuallyUpdatedPlaytime && (
              <span
                className="library-card__manual"
                role="img"
                title={t("manual_playtime_tooltip")}
                aria-label={t("manual_playtime_tooltip")}
              >
                <AlertFillIcon size={12} />
              </span>
            )}
          </span>
          {showsAchievements && (
            <span
              className="library-card__stat"
              title={
                game.achievementsPointsEarnedSum > 0
                  ? t("game_points_tip", {
                      amount: formatNumber(game.achievementsPointsEarnedSum),
                    })
                  : undefined
              }
            >
              <TrophyIcon size={12} />
              {formatNumber(
                Math.min(game.unlockedAchievementCount, game.achievementCount)
              )}
              {" / "}
              {formatNumber(game.achievementCount)}
            </span>
          )}
        </span>
      </div>
    </div>
  );
});
