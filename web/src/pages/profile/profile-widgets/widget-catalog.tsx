import { useContext, type CSSProperties, type ReactElement } from "react";
import { useTranslation } from "react-i18next";
import { userProfileContext } from "@renderer/context";
import { buildGameDetailsPath } from "@renderer/helpers";
import { Link } from "@renderer/components";
import type { UserGame } from "@types";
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

export const WIDGET_TYPES: readonly WidgetType[] = [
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
  { id: "playtime", type: "playtime", w: 1, h: 1, col: 1, row: 2 },
  { id: "friends", type: "friends", w: 1, h: 1, col: 2, row: 2 },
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
