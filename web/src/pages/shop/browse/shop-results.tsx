import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { SearchIcon } from "@primer/octicons-react";
import { Button } from "@renderer/components";
import { useFormat } from "@renderer/hooks";
import { TabEmpty } from "@renderer/pages/profile/profile-content/showcase/tab-empty";
import {
  SHOP_KINDS,
  type ShopFilters,
  type ShopItem,
  type ShopKind,
} from "../catalogue/shop-model";
import { ShopCard } from "../item/shop-card";
import { GameIcon } from "../item/game-icon";
import { useShop } from "../shop-context";
import { GameNotice, GameSummary } from "./game-summary";
import "./shop-results.scss";

interface ShopResultsProps {
  items: readonly ShopItem[];
  filters: ShopFilters;
  isEverythingOwned: boolean;
  onBack: () => void;
  onClear: () => void;
  onShowOwned: () => void;
}

export function ShopResults({
  items,
  filters: { tab, game: slug, search },
  isEverythingOwned,
  onBack,
  onClear,
  onShowOwned,
}: Readonly<ShopResultsProps>) {
  const { t } = useTranslation("shop");

  const { formatNumber } = useFormat();
  const { games } = useShop();
  const game = slug ? (games.get(slug) ?? null) : null;
  const wanted = search.trim();
  const kindTitles: Record<ShopKind, string> = {
    "game-widget": t("tab_game_widgets"),
    frame: t("tab_frames"),
    "hydra-widget": t("tab_hydra_widgets"),
  };
  const groups = SHOP_KINDS.map((kind) => ({
    kind,
    items: items.filter((item) => item.kind === kind),
  })).filter((group) => group.items.length > 0);

  let title = tab === "all" ? t("everything") : kindTitles[tab];
  if (game) title = game.name;
  else if (wanted) title = t("results_for", { search: wanted });

  let empty: ReactNode = null;
  if (items.length === 0) {
    empty = isEverythingOwned ? (
      <TabEmpty icon={SearchIcon} title={t("all_owned")}>
        <Button theme="outline" onClick={onShowOwned}>
          {t("show_owned")}
        </Button>
      </TabEmpty>
    ) : (
      <TabEmpty icon={SearchIcon} title={t("nothing_matches")}>
        <Button theme="outline" onClick={onClear}>
          {t("clear_filters")}
        </Button>
      </TabEmpty>
    );
  }

  return (
    <div className="shop-results">
      <header className="shop-results__header">
        {game && <GameIcon game={game} size={40} />}
        <div className="shop-results__heading">
          <h2>{title}</h2>
          <p>
            {game ? (
              <GameSummary game={game} />
            ) : (
              t("results", { count: items.length })
            )}
          </p>
        </div>
        <Button theme="outline" onClick={onBack}>
          {t("back")}
        </Button>
      </header>
      {game && <GameNotice game={game} />}
      {empty}
      {groups.map((group) => (
        <section key={group.kind}>
          {groups.length > 1 && (
            <h3>
              {kindTitles[group.kind]}{" "}
              <span>{formatNumber(group.items.length)}</span>
            </h3>
          )}
          <div className="shop-results__grid">
            {group.items.map((item) => (
              <ShopCard key={item.id} item={item} />
            ))}
          </div>
        </section>
      ))}
    </div>
  );
}
