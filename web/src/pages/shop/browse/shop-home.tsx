import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { SearchIcon } from "@primer/octicons-react";
import { TabEmpty } from "@renderer/pages/profile/profile-content/showcase/tab-empty";
import type { ShopItem, ShopTab } from "../catalogue/shop-model";
import { GameIcon } from "../item/game-icon";
import { useShop } from "../shop-context";
import { AllOwned } from "./all-owned";
import { GameNotice, GameSummary, useGameContents } from "./game-summary";
import { Shelf } from "./shelf";
import "./shop-home.scss";

const SHELF_LIMIT = 8;
const PICKS_PER_GAME = 2;

interface ShopHomeProps {
  items: readonly ShopItem[];
  isEverythingOwned: boolean;
  onShowOwned: () => void;
  onTabChange: (tab: ShopTab) => void;
}

const pickForYou = (groups: readonly (readonly ShopItem[])[]) =>
  Array.from({ length: PICKS_PER_GAME }, (_, index) =>
    groups.flatMap((group) => group[index] ?? [])
  )
    .flat()
    .slice(0, SHELF_LIMIT);

export function ShopHome({
  items,
  isEverythingOwned,
  onShowOwned,
  onTabChange,
}: Readonly<ShopHomeProps>) {
  const { t } = useTranslation("shop");
  const { games, showGame } = useShop();
  const contentsOf = useGameContents();

  const { byGame, hydraWidgets, generalFrames } = useMemo(() => {
    const groups = new Map<string, ShopItem[]>();
    const widgets: ShopItem[] = [];
    const frames: ShopItem[] = [];
    for (const item of items) {
      if (item.game) {
        const group = groups.get(item.game);
        if (group) group.push(item);
        else groups.set(item.game, [item]);
      } else if (item.kind === "frame") {
        frames.push(item);
      } else {
        widgets.push(item);
      }
    }
    return { byGame: groups, hydraWidgets: widgets, generalFrames: frames };
  }, [items]);

  const allGames = [...games.values()];
  const myGames = allGames.filter(
    ({ isMine, slug }) => isMine && byGame.has(slug)
  );

  if (items.length === 0 && allGames.length === 0) {
    return isEverythingOwned ? (
      <AllOwned onShowOwned={onShowOwned} />
    ) : (
      <TabEmpty icon={SearchIcon} title={t("nothing_matches")} />
    );
  }

  const picks = pickForYou(myGames.map(({ slug }) => byGame.get(slug) ?? []));
  const picksTab = picks.every(({ kind }) => kind === "frame")
    ? "frame"
    : "game-widget";

  return (
    <div className="shop-home">
      {myGames.length > 0 && (
        <Shelf
          title={t("your_games_title")}
          subtitle={t("your_games_text")}
          items={picks}
          seeAllLabel={t("see_everything")}
          onSeeAll={() => onTabChange(picksTab)}
        />
      )}
      {myGames.map((game) => {
        const gameItems = byGame.get(game.slug) ?? [];
        return (
          <Shelf
            key={game.slug}
            icon={<GameIcon game={game} size={32} />}
            title={game.name}
            subtitle={<GameSummary game={game} />}
            notice={<GameNotice game={game} />}
            items={gameItems.slice(0, SHELF_LIMIT)}
            seeAllLabel={t("see_all", { count: gameItems.length })}
            onSeeAll={() => showGame(game.slug)}
          />
        );
      })}
      {hydraWidgets.length > 0 && (
        <Shelf
          title={t("tab_hydra_widgets")}
          subtitle={t("hydra_widgets_text")}
          items={hydraWidgets.slice(0, SHELF_LIMIT)}
          seeAllLabel={t("see_all", { count: hydraWidgets.length })}
          onSeeAll={() => onTabChange("hydra-widget")}
        />
      )}
      {generalFrames.length > 0 && (
        <Shelf
          title={t("general_frames_title")}
          subtitle={t("general_frames_text")}
          items={generalFrames.slice(0, SHELF_LIMIT)}
          seeAllLabel={t("see_all", { count: generalFrames.length })}
          onSeeAll={() => onTabChange("frame")}
        />
      )}
      {allGames.length > 0 && (
        <section className="shop-home__games">
          <header className="shop-home__header">
            <h2>{t("by_game_title")}</h2>
            <p>{t("by_game_text", { count: allGames.length })}</p>
          </header>
          <div className="shop-home__tiles">
            {allGames.map((game) => (
              <button
                key={game.slug}
                type="button"
                className="shop-home__tile"
                data-track="shop_game"
                onClick={() => showGame(game.slug)}
              >
                <GameIcon game={game} size={40} />
                <span>
                  <b>{game.name}</b>
                  <small>{contentsOf(game).join(" · ")}</small>
                </span>
                {game.isMine && (
                  <i className="shop-game-dot" title={t("in_library")} />
                )}
              </button>
            ))}
          </div>
        </section>
      )}
    </div>
  );
}
