import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  BookIcon,
  CheckIcon,
  HeartIcon,
  ClockIcon,
  SearchIcon,
  TrophyIcon,
} from "@primer/octicons-react";
import cn from "classnames";
import { useFormat } from "@renderer/hooks";
import type { UserGame } from "@types";
import { gameCover, gameKey } from "../widgets/game-art";
import { matchesSearch, toSearchText } from "../search-text";
import { ListEmpty, SearchEmpty } from "./list-empty";
import "./game-picker.scss";

const SHORT_LIST = 5;
const SEARCH_LIMIT = 30;

type PickerTab = "recent" | "most" | "favorites";

const TAB_IDS: readonly PickerTab[] = ["recent", "most", "favorites"];

const TAB_LABELS: Record<PickerTab, string> = {
  recent: "widget_pick_recent",
  most: "widget_pick_most",
  favorites: "widget_pick_favorites",
};

const lastPlayed = (game: UserGame) =>
  game.lastTimePlayed ? new Date(game.lastTimePlayed).getTime() : 0;

const SORTERS: Record<PickerTab, (a: UserGame, b: UserGame) => number> = {
  recent: (a, b) => lastPlayed(b) - lastPlayed(a),
  most: (a, b) => b.playTimeInSeconds - a.playTimeInSeconds,
  favorites: (a, b) => lastPlayed(b) - lastPlayed(a),
};

interface GamePickerProps {
  games: readonly UserGame[];
  selectedKey: string | null;
  onPick: (game: UserGame) => void;
}

export function GamePicker({
  games,
  selectedKey,
  onPick,
}: Readonly<GamePickerProps>) {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const [query, setQuery] = useState("");
  const [tab, setTab] = useState<PickerTab>("recent");
  const needle = toSearchText(query);

  const rows = useMemo(() => {
    if (needle) {
      return games
        .filter((game) => matchesSearch(needle, [game.title]))
        .slice(0, SEARCH_LIMIT);
    }
    const pool =
      tab === "favorites" ? games.filter((game) => game.isFavorite) : games;
    return [...pool].sort(SORTERS[tab]).slice(0, SHORT_LIST);
  }, [games, needle, tab]);

  const footer = needle
    ? rows.length > 0 && t("widget_pick_matches", { count: rows.length })
    : t("widget_pick_more", { count: games.length });

  if (games.length === 0) {
    return (
      <ListEmpty
        icon={BookIcon}
        title={t("widget_games_empty_title")}
        text={t("widget_games_empty_text")}
      />
    );
  }

  return (
    <div className="game-picker">
      <label className="game-picker__search">
        <SearchIcon size={16} />
        <input
          type="search"
          spellCheck={false}
          value={query}
          placeholder={t("widget_search_game")}
          aria-label={t("widget_search_game")}
          onChange={(event) => setQuery(event.target.value)}
        />
      </label>

      {!needle && (
        <div className="game-picker__tabs" role="tablist">
          {TAB_IDS.map((id) => (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={tab === id}
              className={cn("game-picker__tab", {
                "game-picker__tab--on": tab === id,
              })}
              onClick={() => setTab(id)}
            >
              {t(TAB_LABELS[id])}
            </button>
          ))}
        </div>
      )}

      {needle && rows.length === 0 && (
        <SearchEmpty query={query} onClear={() => setQuery("")} />
      )}

      {!needle && tab === "favorites" && rows.length === 0 && (
        <ListEmpty
          icon={HeartIcon}
          title={t("widget_favorites_empty_title")}
          text={t("widget_favorites_empty_text")}
        />
      )}

      <div className="game-picker__list" role="listbox">
        {rows.map((game) => {
          const key = gameKey(game);
          const isOn = key === selectedKey;
          const cover = gameCover(game);
          return (
            <button
              key={key}
              type="button"
              role="option"
              aria-selected={isOn}
              className={cn("game-picker__row", {
                "game-picker__row--on": isOn,
              })}
              onClick={() => onPick(game)}
            >
              {cover ? (
                <img src={cover} alt="" loading="lazy" />
              ) : (
                <span className="game-picker__cover" />
              )}
              <span className="game-picker__text">
                <b>{game.title}</b>
                <span className="game-picker__stats">
                  <span>
                    <ClockIcon size={13} />
                    {t("widget_hours_short", {
                      hours: formatNumber(
                        Math.round(game.playTimeInSeconds / 3600)
                      ),
                    })}
                  </span>
                  {game.achievementCount > 0 && (
                    <span>
                      <TrophyIcon size={13} />
                      {game.unlockedAchievementCount}/{game.achievementCount}
                    </span>
                  )}
                </span>
              </span>
              {isOn && <CheckIcon size={16} className="game-picker__check" />}
            </button>
          );
        })}
      </div>

      {footer && (
        <p className="game-picker__more">
          <SearchIcon size={14} />
          {footer}
        </p>
      )}
    </div>
  );
}
