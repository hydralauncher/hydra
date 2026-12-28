import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import type { ShopGame } from "../catalogue/shop-games";
import type { ShopItem, ShopTab } from "../catalogue/shop-model";
import { GameIcon } from "../item/game-icon";
import { useShop } from "../shop-context";
import { Shelf } from "./shelf";
import "./shop-home.scss";

const SHELF_LIMIT = 8;

interface ShopHomeProps {
  items: readonly ShopItem[];
  onTabChange: (tab: ShopTab) => void;
}

const useGameContents = () => {
  const { t } = useTranslation("shop");
  return (game: ShopGame) =>
    [
      game.widgetCount > 0 && t("widget_count", { count: game.widgetCount }),
      game.frameCount > 0 && t("frame_count", { count: game.frameCount }),
    ].filter((part): part is string => Boolean(part));
};

function GameShelf({
  game,
  items,
}: Readonly<{ game: ShopGame; items: readonly ShopItem[] }>) {
  const { t } = useTranslation("shop");
  const { areSavesKnown, showGame } = useShop();
  const contentsOf = useGameContents();
  const readsSave = game.widgetCount > 0;
  const isSaveMissing = readsSave && areSavesKnown && !game.hasSave;
  let status = t("in_library");
  if (game.hasSave) status = t("your_save");
  else if (isSaveMissing) status = t("no_save");

  return (
    <Shelf
      title={
        <>
          <GameIcon game={game} size={24} />
          {game.name}
        </>
      }
      subtitle={
        <>
          <i
            className={cn("shop-home__dot", {
              "shop-home__dot--off": isSaveMissing,
            })}
          />
          {[status, ...contentsOf(game)].join(" · ")}
        </>
      }
      notice={
        isSaveMissing && (
          <div className="shop-home__notice">
            <b>{t("no_save_title", { game: game.name })}</b>
            <span>{t("no_save_text")}</span>
          </div>
        )
      }
      items={items.slice(0, SHELF_LIMIT)}
      seeAllLabel={t("see_all", { count: items.length })}
      onSeeAll={() => showGame(game.slug)}
    />
  );
}

export function ShopHome({ items, onTabChange }: Readonly<ShopHomeProps>) {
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

  return (
    <div className="shop-home">
      {myGames.length > 0 && (
        <div className="shop-home__group">
          <header className="shop-home__header">
            <h2>{t("your_games_title")}</h2>
            <p>{t("your_games_text")}</p>
          </header>
          {myGames.map((game) => (
            <GameShelf
              key={game.slug}
              game={game}
              items={byGame.get(game.slug) ?? []}
            />
          ))}
        </div>
      )}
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
        <section className="shop-home__group">
          <header className="shop-home__header">
            <h2>{t("by_game_title")}</h2>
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
                  <i
                    className="shop-home__dot"
                    role="img"
                    title={t("in_library")}
                    aria-label={t("in_library")}
                  />
                )}
              </button>
            ))}
          </div>
        </section>
      )}
    </div>
  );
}
