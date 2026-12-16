import {
  useContext,
  type CSSProperties,
  type ReactElement,
  type ReactNode,
} from "react";
import { useTranslation } from "react-i18next";
import { userProfileContext } from "@renderer/context";
import { buildGameDetailsPath } from "@renderer/helpers";
import { Link } from "@renderer/components";
import { XpBar } from "@renderer/components/gamification";
import { ClockIcon, HeartFillIcon, TrophyIcon } from "@primer/octicons-react";
import type { UserGame } from "@types";
import { useProfileGamification } from "../use-profile-gamification";
import type { PlacedWidget, WidgetSize } from "./grid-model";

export type WidgetCategory = "profile" | "stats";

export interface WidgetType {
  id: string;
  category: WidgetCategory;
  sizes: readonly WidgetSize[];
  one: boolean;
  mini: readonly MiniBlock[];
  Body: (props: { widget: PlacedWidget; editing: boolean }) => ReactElement;
}

type MiniBlock = readonly [
  kind: string,
  x: number,
  y: number,
  w: number,
  h: number,
];

const HEADER: MiniBlock = ["t", 6, 9, 30, 6];

const repeat = (count: number, block: (i: number) => MiniBlock) =>
  Array.from({ length: count }, (_, i) => block(i));

const COVERS_PER_ROW = 10;

function favoriteGames(pinned: UserGame[], library: UserGame[], max: number) {
  const seen = new Set<string>();
  const pick: UserGame[] = [];
  const add = (game: UserGame) => {
    const id = `${game.shop}:${game.objectId}`;
    if (seen.has(id) || pick.length >= max) return;
    seen.add(id);
    pick.push(game);
  };
  [...pinned, ...library].filter((g) => g.isFavorite).forEach(add);
  pinned.forEach(add);
  library
    .slice()
    .sort((a, b) => b.playTimeInSeconds - a.playTimeInSeconds)
    .forEach(add);
  return pick;
}

function FavoriteGamesBody({
  widget,
  editing,
}: {
  widget: PlacedWidget;
  editing: boolean;
}) {
  const { t } = useTranslation("user_profile");
  const { pinnedGames, libraryGames } = useContext(userProfileContext);
  const games = favoriteGames(
    pinnedGames,
    libraryGames,
    COVERS_PER_ROW * widget.h
  );

  return (
    <div className="pw__in pw__in--covers">
      <span className="pw__lbl">{t("widget_favgames_name")}</span>
      {games.length === 0 ? (
        <span className="pw__meta">{t("widget_favgames_empty")}</span>
      ) : (
        <div
          className="pw__covers"
          style={{ "--rows": widget.h } as CSSProperties}
        >
          {games.map((game) => {
            const cover = game.customLibraryImageUrl ?? game.coverImageUrl;
            const image = cover ? (
              <img src={cover} alt={game.title} title={game.title} />
            ) : (
              <span className="pw__cover-empty" title={game.title}>
                {game.title}
              </span>
            );
            return editing ? (
              <span key={`${game.shop}:${game.objectId}`}>{image}</span>
            ) : (
              <Link
                key={`${game.shop}:${game.objectId}`}
                to={buildGameDetailsPath(game)}
                aria-label={game.title}
              >
                {image}
              </Link>
            );
          })}
        </div>
      )}
    </div>
  );
}

function PlaytimeBody() {
  const { t, i18n } = useTranslation("user_profile");
  const { userStats, libraryGames } = useContext(userProfileContext);
  const seconds = userStats?.totalPlayTimeInSeconds.value ?? 0;
  const hours = Math.floor(seconds / 3600);
  const games = userStats?.libraryCount ?? libraryGames.length;
  const format = new Intl.NumberFormat(i18n.language);

  return (
    <div className="pw__in">
      <span className="pw__lbl">{t("widget_playtime_name")}</span>
      <span className="pw__sp" />
      <span className="pw__big">
        {t("widget_playtime_hours", { hours: format.format(hours) })}
      </span>
      <span className="pw__meta">
        {t("widget_playtime_games", { count: games })}
      </span>
    </div>
  );
}

function FriendsBody() {
  const { t } = useTranslation("user_profile");
  const { userProfile, userStats } = useContext(userProfileContext);
  const friends = userProfile?.friends ?? [];
  const total = userStats?.friendsCount ?? userProfile?.totalFriends ?? 0;
  const online = friends.filter((f) => f.isOnline || f.currentGame).length;

  return (
    <div className="pw__in">
      <span className="pw__lbl">{t("widget_friends_name")}</span>
      <span className="pw__sp" />
      <div className="pw__avs">
        {friends.slice(0, 5).map((friend) =>
          friend.profileImageUrl ? (
            <img
              key={friend.id}
              src={friend.profileImageUrl}
              alt={friend.displayName}
              title={friend.displayName}
            />
          ) : (
            <span
              key={friend.id}
              className="pw__av-empty"
              title={friend.displayName}
            >
              {friend.displayName.slice(0, 1).toUpperCase()}
            </span>
          )
        )}
      </div>
      <span className="pw__mid">{total}</span>
      <span className="pw__meta">
        <span className="pw__dot" />
        {t("widget_friends_online", { count: online })}
      </span>
    </div>
  );
}

const heroOf = (game: UserGame) =>
  game.customLibraryHeroImageUrl ??
  game.libraryHeroImageUrl ??
  game.customLibraryImageUrl ??
  game.coverImageUrl;

const coverOf = (game: UserGame) =>
  game.customLibraryImageUrl ?? game.coverImageUrl ?? heroOf(game);

const byPlaytime = (a: UserGame, b: UserGame) =>
  b.playTimeInSeconds - a.playTimeInSeconds;

const playedAt = (game: UserGame) =>
  game.lastTimePlayed ? new Date(game.lastTimePlayed).getTime() : 0;

function useHours() {
  const { i18n } = useTranslation();
  const format = new Intl.NumberFormat(i18n.language);
  return (seconds: number) => format.format(Math.floor(seconds / 3600));
}

function GameLink({
  game,
  editing,
  className,
  children,
}: {
  game: UserGame;
  editing: boolean;
  className: string;
  children: ReactNode;
}) {
  if (editing) return <div className={className}>{children}</div>;
  return (
    <Link
      to={buildGameDetailsPath(game)}
      className={className}
      aria-label={game.title}
    >
      {children}
    </Link>
  );
}

function FavoriteGameBody({
  widget,
  editing,
}: {
  widget: PlacedWidget;
  editing: boolean;
}) {
  const { t } = useTranslation("user_profile");
  const hours = useHours();
  const { libraryGames, pinnedGames } = useContext(userProfileContext);
  const game =
    [...libraryGames].filter((g) => g.isFavorite).sort(byPlaytime)[0] ??
    pinnedGames[0] ??
    [...libraryGames].sort(byPlaytime)[0];

  if (!game) {
    return (
      <div className="pw__in">
        <span className="pw__lbl">{t("widget_fav_name")}</span>
        <span className="pw__sp" />
        <span className="pw__meta">{t("widget_fav_empty")}</span>
      </div>
    );
  }

  const tall = widget.w < widget.h;
  const image = tall ? coverOf(game) : heroOf(game);

  return (
    <GameLink
      game={game}
      editing={editing}
      className={`pw-fav${tall ? " pw-fav--tall" : ""}`}
    >
      {image && <img className="pw-fav__bg" src={image} alt="" />}
      <div className="pw-fav__fade" />
      <span className="pw-fav__tag">
        <HeartFillIcon size={12} />
        {t("widget_fav_tag")}
      </span>
      <div className="pw-fav__tx">
        <h2 className="pw-fav__t">{game.title}</h2>
        <span className="pw-fav__st">
          <span title={t("widget_playtime_name")}>
            <ClockIcon size={14} />
            {t("widget_playtime_hours", {
              hours: hours(game.playTimeInSeconds),
            })}
          </span>
          {game.achievementCount > 0 && (
            <span title={t("widget_ach_name")}>
              <TrophyIcon size={14} />
              {game.unlockedAchievementCount}/{game.achievementCount}
            </span>
          )}
        </span>
      </div>
    </GameLink>
  );
}

function NowPlayingBody({ editing }: { editing: boolean }) {
  const { t } = useTranslation("user_profile");
  const hours = useHours();
  const { userProfile, libraryGames } = useContext(userProfileContext);
  const current = userProfile?.currentGame;
  const live =
    current && !current.isHiddenFromOthers
      ? libraryGames.find(
          (g) => g.objectId === current.objectId && g.shop === current.shop
        )
      : undefined;
  const last = [...(userProfile?.recentGames ?? []), ...libraryGames]
    .filter((g) => playedAt(g) > 0)
    .sort((a, b) => playedAt(b) - playedAt(a))[0];
  const game = live ?? last;

  if (!game) {
    return (
      <div className="pw__in">
        <span className="pw__lbl">{t("widget_now_name")}</span>
        <span className="pw__sp" />
        <span className="pw__meta">{t("widget_now_empty")}</span>
      </div>
    );
  }

  const image = heroOf(game);
  const chips = [
    t("widget_now_hours", { hours: hours(game.playTimeInSeconds) }),
    game.achievementCount > 0
      ? t("widget_now_achievements", {
          unlocked: game.unlockedAchievementCount,
          total: game.achievementCount,
        })
      : null,
  ].filter(Boolean);

  return (
    <GameLink game={game} editing={editing} className="pw-now">
      {image && <img className="pw-now__bg" src={image} alt="" />}
      <div className="pw-now__fade" />
      <div className="pw-now__pad">
        <span className="pw__lbl">
          {live && <span className="pw__dot" />}
          {t(live ? "widget_now_live" : "widget_now_last")}
        </span>
        <h2 className="pw-now__t">{game.title}</h2>
        <div className="pw-chips">
          {chips.map((chip) => (
            <span key={chip} className="pw-chip">
              {chip}
            </span>
          ))}
        </div>
      </div>
    </GameLink>
  );
}

function LevelBody() {
  const { t, i18n } = useTranslation("user_profile");
  const { level } = useProfileGamification();
  const format = new Intl.NumberFormat(i18n.language);

  if (!level) {
    return (
      <div className="pw__in">
        <span className="pw__lbl">{t("widget_level_name")}</span>
        <span className="pw__sp" />
        <span className="pw__meta">{t("widget_level_off")}</span>
      </div>
    );
  }

  const max = level.xpToNextLevel === null;
  const pct = max
    ? 100
    : Math.round(
        (Math.min(level.xp, level.xpToNextLevel ?? 0) /
          Math.max(1, level.xpToNextLevel ?? 1)) *
          100
      );

  return (
    <div className="pw__in pw-lw">
      <span className="pw__lbl">{t("widget_level_name")}</span>
      <div className="pw-lw__grp">
        <span className="pw-lw__n">{level.level}</span>
        <XpBar xp={level.xp} xpToNextLevel={level.xpToNextLevel} />
        <div className="pw-lw__ft">
          <span>
            {max
              ? t("widget_level_max")
              : t("widget_level_left", {
                  xp: format.format(
                    Math.max(0, (level.xpToNextLevel ?? 0) - level.xp)
                  ),
                  level: level.level + 1,
                })}
          </span>
          <span>{pct}%</span>
        </div>
      </div>
    </div>
  );
}

function AchievementsBody() {
  const { t, i18n } = useTranslation("user_profile");
  const { userStats, libraryGames } = useContext(userProfileContext);
  const format = new Intl.NumberFormat(i18n.language);
  const unlocked =
    userStats?.unlockedAchievementSum ??
    libraryGames.reduce((sum, g) => sum + g.unlockedAchievementCount, 0);
  const points = userStats?.achievementsPointsEarnedSum;

  return (
    <div className="pw__in">
      <span className="pw__lbl">{t("widget_ach_name")}</span>
      <span className="pw__sp" />
      <span className="pw__big">{format.format(unlocked)}</span>
      <span className="pw__meta">
        {points
          ? t("widget_ach_points", {
              points: format.format(points.value),
              top: points.topPercentile,
            })
          : t("widget_ach_unlocked")}
      </span>
    </div>
  );
}

const ART = (blocks: MiniBlock[]): MiniBlock[] => [
  ["i", 0, 0, 100, 100],
  ...blocks,
];

export const WIDGET_TYPES: readonly WidgetType[] = [
  {
    id: "fav",
    category: "profile",
    sizes: [
      [2, 2],
      [1, 2],
      [3, 2],
    ],
    one: true,
    mini: ART([
      ["a", 6, 62, 46, 9],
      ["l", 6, 78, 32, 5],
    ]),
    Body: FavoriteGameBody,
  },
  {
    id: "now",
    category: "profile",
    sizes: [
      [2, 1],
      [4, 1],
    ],
    one: true,
    mini: ART([
      ["l", 6, 30, 30, 5],
      ["a", 6, 42, 50, 9],
      ["p", 6, 62, 15, 9],
      ["p", 24, 62, 20, 9],
    ]),
    Body: NowPlayingBody,
  },
  {
    id: "favgames",
    category: "profile",
    sizes: [
      [4, 1],
      [2, 1],
      [4, 2],
      [2, 2],
    ],
    one: true,
    mini: [HEADER, ...repeat(6, (i) => ["i", 6 + i * 15.4, 26, 12.6, 62])],
    Body: FavoriteGamesBody,
  },
  {
    id: "playtime",
    category: "stats",
    sizes: [[1, 1]],
    one: true,
    mini: [HEADER, ["a", 6, 42, 40, 20], ["l", 6, 74, 50, 5]],
    Body: PlaytimeBody,
  },
  {
    id: "level",
    category: "stats",
    sizes: [[1, 1]],
    one: true,
    mini: [
      HEADER,
      ["a", 6, 36, 22, 20],
      ["b", 6, 70, 88, 5],
      ["a", 6, 70, 56, 5],
      ["l", 6, 83, 34, 4],
    ],
    Body: LevelBody,
  },
  {
    id: "ach",
    category: "stats",
    sizes: [[1, 1]],
    one: true,
    mini: [HEADER, ["a", 6, 42, 40, 20], ["l", 6, 74, 60, 5]],
    Body: AchievementsBody,
  },
  {
    id: "friends",
    category: "stats",
    sizes: [[1, 1]],
    one: true,
    mini: [
      HEADER,
      ...repeat(4, (i) => ["c", 6 + i * 9, 30, 11, 18]),
      ["a", 6, 60, 18, 13],
      ["l", 6, 80, 30, 5],
    ],
    Body: FriendsBody,
  },
];

export const widgetType = (id: string) =>
  WIDGET_TYPES.find((type) => type.id === id);

export const DEFAULT_LAYOUT: readonly PlacedWidget[] = [
  { id: "favgames", type: "favgames", w: 4, h: 1, col: 1, row: 1 },
  { id: "fav", type: "fav", w: 2, h: 2, col: 1, row: 2 },
  { id: "now", type: "now", w: 2, h: 1, col: 3, row: 2 },
  { id: "level", type: "level", w: 1, h: 1, col: 3, row: 3 },
  { id: "ach", type: "ach", w: 1, h: 1, col: 4, row: 3 },
  { id: "playtime", type: "playtime", w: 1, h: 1, col: 1, row: 4 },
  { id: "friends", type: "friends", w: 1, h: 1, col: 2, row: 4 },
];

export function MiniPreview({ type }: { type: WidgetType }) {
  return (
    <span className="pw-mini" aria-hidden="true">
      {type.mini.map(([kind, x, y, w, h], i) => (
        <span
          key={i}
          className={`pw-mini__b pw-mini__b--${kind}`}
          style={{
            left: `${x}%`,
            top: `${y}%`,
            width: `${w}%`,
            height: `${h}%`,
          }}
        />
      ))}
    </span>
  );
}
