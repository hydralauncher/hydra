import { useState } from "react";
import { useTranslation } from "react-i18next";
import { AppsIcon, ChevronDownIcon } from "@primer/octicons-react";
import { Button, CheckboxField } from "@renderer/components";
import {
  TabMenu,
  TabMenuHeading,
  TabMenuRadioGroup,
  TabMenuRadioItem,
} from "@renderer/pages/profile/profile-content/showcase/tab-menu";
import { TabToolbar } from "@renderer/pages/profile/profile-content/showcase/tab-toolbar";
import type { ShopGame } from "../catalogue/shop-games";
import {
  SHOP_SORTS,
  type ShopFilters as Filters,
  type ShopSort,
} from "../catalogue/shop-model";
import { GameIcon } from "../item/game-icon";
import "./shop-filters.scss";

const ALL_GAMES = "all";
const MENU_WIDTH = 280;
const MENU_MAX_HEIGHT = "min(480px, 60vh)";

export interface GameOption {
  game: ShopGame;
  count: number;
}

interface ShopFiltersProps {
  filters: Filters;
  gameOptions: readonly GameOption[];
  resultCount: number | null;
  onFiltersChange: (update: Partial<Filters>) => void;
  onClear: () => void;
}

export function ShopFilters({
  filters,
  gameOptions,
  resultCount,
  onFiltersChange,
  onClear,
}: Readonly<ShopFiltersProps>) {
  const { t } = useTranslation("shop");
  const [isGameMenuOpen, setIsGameMenuOpen] = useState(false);
  const selected = gameOptions.find(({ game }) => game.slug === filters.game);
  const hasFilters = Boolean(filters.game || filters.search.trim());

  const sortLabels: Record<ShopSort, string> = {
    featured: t("sort_featured"),
    newest: t("sort_newest"),
    cheapest: t("sort_cheapest"),
    priciest: t("sort_priciest"),
  };
  const groups = [
    [t("your_games"), gameOptions.filter(({ game }) => game.isMine)],
    [t("other_games"), gameOptions.filter(({ game }) => !game.isMine)],
  ] as const;

  return (
    <div className="shop-filters">
      <TabToolbar
        search={{
          value: filters.search,
          placeholder: t("search"),
          onChange: (search) => onFiltersChange({ search }),
        }}
      >
        {gameOptions.length > 0 && (
          <TabMenu
            label={t("filter_game")}
            track="shop_game"
            width={MENU_WIDTH}
            maxHeight={MENU_MAX_HEIGHT}
            open={isGameMenuOpen}
            onOpenChange={setIsGameMenuOpen}
            trigger={
              <>
                {selected ? (
                  <GameIcon game={selected.game} size={18} />
                ) : (
                  <AppsIcon size={16} />
                )}
                <span className="shop-filters__game">
                  {selected?.game.name ?? t("filter_game")}
                </span>
                <ChevronDownIcon size={16} />
              </>
            }
          >
            <TabMenuRadioGroup
              value={filters.game ?? ALL_GAMES}
              onValueChange={(slug) =>
                onFiltersChange({ game: slug === ALL_GAMES ? null : slug })
              }
            >
              <TabMenuRadioItem
                value={ALL_GAMES}
                icon={<AppsIcon size={16} />}
                label={t("every_game")}
              />
              {groups.map(
                ([title, options]) =>
                  options.length > 0 && (
                    <div key={title} role="group" aria-label={title}>
                      <TabMenuHeading>{title}</TabMenuHeading>
                      {options.map(({ game, count }) => (
                        <TabMenuRadioItem
                          key={game.slug}
                          value={game.slug}
                          icon={<GameIcon game={game} size={20} />}
                          label={game.name}
                          count={count}
                        />
                      ))}
                    </div>
                  )
              )}
            </TabMenuRadioGroup>
          </TabMenu>
        )}
        <TabMenu
          label={t("sort")}
          trigger={
            <>
              {sortLabels[filters.sort]}
              <ChevronDownIcon size={16} />
            </>
          }
        >
          <TabMenuHeading>{t("sort")}</TabMenuHeading>
          <TabMenuRadioGroup
            value={filters.sort}
            onValueChange={(sort) =>
              onFiltersChange({ sort: sort as ShopSort })
            }
          >
            {SHOP_SORTS.map((sort) => (
              <TabMenuRadioItem
                key={sort}
                value={sort}
                label={sortLabels[sort]}
                mark="check"
              />
            ))}
          </TabMenuRadioGroup>
        </TabMenu>
      </TabToolbar>
      <div className="shop-filters__row">
        <CheckboxField
          label={t("show_owned")}
          checked={filters.showOwned}
          onChange={() => onFiltersChange({ showOwned: !filters.showOwned })}
        />
        {hasFilters && (
          <Button theme="outline" size="small" onClick={onClear}>
            {t("clear_filters")}
          </Button>
        )}
        {resultCount !== null && resultCount > 0 && (
          <span className="shop-filters__count" role="status">
            {t("results", { count: resultCount })}
          </span>
        )}
      </div>
    </div>
  );
}
