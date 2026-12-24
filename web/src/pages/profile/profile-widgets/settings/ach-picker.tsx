import { useCallback, useContext, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  ChevronDownIcon,
  SearchIcon,
  TrophyIcon,
} from "@primer/octicons-react";
import cn from "classnames";
import { userProfileContext } from "@renderer/context";
import type { UserAchievement, UserGame } from "@types";
import {
  achMax,
  ACH_TIER_KEYS,
  achKey,
  achTier,
  formatAchPercent,
  type AchRef,
} from "../widgets/ach-settings-model";
import { gameKey } from "../widgets/game-art";
import { loadGameAchievements } from "../widgets/game-achievements";
import { useProfileGames } from "../widgets/use-profile-games";
import {
  ENGLISH,
  isEnglish,
  matchesSearch,
  toSearchText,
} from "../search-text";
import { ListEmpty, SearchEmpty } from "./list-empty";

const ROWS_CAP = 12;

interface AchPickerProps {
  picked: AchRef[];
  onToggle: (ref: AchRef) => void;
}

function useUnlocked(
  userId: string | undefined,
  game: UserGame,
  language: string,
  open: boolean
) {
  const [list, setList] = useState<UserAchievement[] | null>(null);
  useEffect(() => {
    if (!open || !userId) return undefined;
    let cancelled = false;
    loadGameAchievements(userId, game, language)
      .then((all) => {
        if (!cancelled)
          setList(all.filter((achievement) => achievement.unlocked !== false));
      })
      .catch(() => {
        if (!cancelled) setList([]);
      });
    return () => {
      cancelled = true;
    };
  }, [open, userId, game, language]);
  return list;
}

interface GroupProps {
  game: UserGame;
  query: string;
  picked: AchRef[];
  onToggle: (ref: AchRef) => void;
  onMiss: (key: string, isMiss: boolean) => void;
}

function AchGroup({
  game,
  query,
  picked,
  onToggle,
  onMiss,
}: Readonly<GroupProps>) {
  const { t, i18n } = useTranslation("user_profile");
  const { userProfile } = useContext(userProfileContext);
  const [isOpen, setOpen] = useState(false);
  const [showAll, setShowAll] = useState(false);
  const open = isOpen || query.length > 0;
  const list = useUnlocked(userProfile?.id, game, i18n.language, open);
  const needsEnglish = query.length > 0 && !isEnglish(i18n.language);
  const english = useUnlocked(userProfile?.id, game, ENGLISH, needsEnglish);
  const englishByName = useMemo(
    () => new Map((english ?? []).map((item) => [item.name, item])),
    [english]
  );
  const titleHit = matchesSearch(query, [game.title]);
  const rows = (list ?? []).filter(
    (achievement) =>
      !query ||
      titleHit ||
      matchesSearch(
        query,
        [achievement, englishByName.get(achievement.name)].map(
          (item) => item && `${item.displayName} ${item.description ?? ""}`
        )
      )
  );
  const pickedKeys = picked.map(achKey);
  const inGame = picked.filter(
    (ref) => ref.shop === game.shop && ref.objectId === game.objectId
  ).length;
  const isFull = picked.length >= achMax();
  const hasNoRows = Boolean(query && rows.length === 0 && !titleHit);
  const isMiss =
    hasNoRows && list !== null && (!needsEnglish || english !== null);
  const key = gameKey(game);

  useEffect(() => {
    onMiss(key, isMiss);
  }, [key, isMiss, onMiss]);

  if (hasNoRows) return null;

  const shown = showAll || query ? rows : rows.slice(0, ROWS_CAP);

  return (
    <div>
      <button
        type="button"
        className={cn("ach-groups__head", { "ach-groups__head--open": open })}
        aria-expanded={open}
        onClick={() => setOpen(!isOpen)}
      >
        {game.iconUrl && (
          <img className="ach-groups__icon" src={game.iconUrl} alt="" />
        )}
        <span className="ach-groups__title">
          <b>{game.title}</b>
          <span>
            {inGame > 0 &&
              `${t("widget_ach_in_showcase", { count: inGame })} · `}
            {t("widget_ach_unlocked", { count: game.unlockedAchievementCount })}
          </span>
        </span>
        <span className="ach-groups__line" aria-hidden />
        <span className="ach-groups__count">
          {query && list ? rows.length : game.unlockedAchievementCount}
        </span>
        <ChevronDownIcon size={16} className="ach-groups__chevron" />
      </button>
      {open && (
        <div className="ach-groups__rows">
          {shown.map((achievement) => {
            const ref = {
              shop: game.shop,
              objectId: game.objectId,
              name: achievement.name,
            };
            const at = pickedKeys.indexOf(achKey(ref));
            const isOn = at > -1;
            const isDisabled = !isOn && isFull;
            const percentage = achievement.globalUnlockPercentage ?? null;
            const tier = achTier(percentage);
            return (
              <button
                key={achievement.name}
                type="button"
                role="checkbox"
                aria-checked={isOn}
                aria-disabled={isDisabled}
                title={
                  isDisabled
                    ? t("widget_ach_full", { max: achMax() })
                    : achievement.description
                }
                className={cn("ach-groups__row", {
                  "ach-groups__row--on": isOn,
                  "ach-groups__row--disabled": isDisabled,
                })}
                onClick={() => onToggle(ref)}
              >
                <img
                  className="ach-groups__achievement-icon"
                  src={achievement.icon}
                  alt=""
                  loading="lazy"
                />
                <span className="ach-groups__text">
                  <b>{achievement.displayName}</b>
                  <span>{achievement.description}</span>
                </span>
                {percentage !== null && (
                  <span className="ach-groups__rarity">
                    <b>{formatAchPercent(percentage)}%</b>
                    <i className={`ach-groups__tier ach-groups__tier--${tier}`}>
                      {t(ACH_TIER_KEYS[tier])}
                    </i>
                  </span>
                )}
                <span className="ach-groups__check">{isOn ? at + 1 : ""}</span>
              </button>
            );
          })}
          {!showAll && !query && rows.length > ROWS_CAP && (
            <button
              type="button"
              className="ach-groups__more"
              onClick={() => setShowAll(true)}
            >
              {t("widget_ach_show_all", { count: rows.length })}
            </button>
          )}
        </div>
      )}
    </div>
  );
}

export function AchPicker({ picked, onToggle }: Readonly<AchPickerProps>) {
  const { t } = useTranslation("user_profile");
  const games = useProfileGames();
  const [query, setQuery] = useState("");
  const withAchievements = useMemo(
    () => games.filter((game) => game.unlockedAchievementCount > 0),
    [games]
  );
  const term = toSearchText(query);
  const [misses, setMisses] = useState<ReadonlySet<string>>(new Set());
  const onMiss = useCallback((key: string, isMiss: boolean) => {
    setMisses((current) => {
      if (current.has(key) === isMiss) return current;
      const next = new Set(current);
      if (isMiss) next.add(key);
      else next.delete(key);
      return next;
    });
  }, []);
  const isNoMatch =
    Boolean(term) &&
    withAchievements.every((game) => misses.has(gameKey(game)));

  if (withAchievements.length === 0) {
    return (
      <ListEmpty
        icon={TrophyIcon}
        title={t("widget_ach_empty_title")}
        text={t("widget_ach_empty_text")}
      />
    );
  }

  return (
    <>
      <label className="game-picker__search">
        <SearchIcon size={16} />
        <input
          type="text"
          spellCheck={false}
          value={query}
          placeholder={t("widget_ach_search")}
          aria-label={t("widget_ach_search")}
          onChange={(event) => setQuery(event.target.value)}
        />
      </label>
      <div className="ach-groups">
        {withAchievements.map((game) => (
          <AchGroup
            key={`${game.shop}:${game.objectId}`}
            game={game}
            query={term}
            picked={picked}
            onToggle={onToggle}
            onMiss={onMiss}
          />
        ))}
      </div>
      {isNoMatch && <SearchEmpty query={query} onClear={() => setQuery("")} />}
    </>
  );
}
