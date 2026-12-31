import * as DropdownMenu from "@radix-ui/react-dropdown-menu";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  AppsIcon,
  ChevronDownIcon,
  SearchIcon,
  SortDescIcon,
} from "@primer/octicons-react";
import { Button, CheckboxField } from "@renderer/components";
import {
  TabMenu,
  TabMenuHeading,
  TabMenuRadioGroup,
  TabMenuRadioItem,
} from "@renderer/pages/profile/profile-content/showcase/tab-menu";
import {
  matchesSearch,
  toSearchText,
} from "@renderer/pages/profile/profile-widgets/search-text";
import type { ShopGame } from "../catalogue/shop-games";
import {
  SHOP_SORTS,
  type ShopFilters as Filters,
  type ShopSort,
} from "../catalogue/shop-model";
import { GameIcon } from "../item/game-icon";
import "./shop-filters.scss";

const ALL_GAMES = "all";
const MENU_WIDTH = 320;
const MENU_MAX_HEIGHT = "min(420px, 60vh)";
const OPTION_SELECTOR = "[role=menuitemradio]:not([data-disabled])";
const MENU_KEYS = new Set(["Escape", "Tab"]);

const focusOption = (input: HTMLElement, key: string) => {
  const options = input
    .closest("[role=menu]")
    ?.querySelectorAll<HTMLElement>(OPTION_SELECTOR);
  const index = key === "ArrowDown" ? 0 : (options?.length ?? 0) - 1;
  options?.[index]?.focus();
};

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
  const [gameSearch, setGameSearch] = useState("");
  const selected = gameOptions.find(({ game }) => game.slug === filters.game);
  const hasFilters = Boolean(
    filters.game || filters.search.trim() || filters.showOwned
  );
  const needle = toSearchText(gameSearch);
  const found = needle
    ? gameOptions.filter(({ game }) => matchesSearch(needle, [game.name]))
    : gameOptions;

  const sortLabels: Record<ShopSort, string> = {
    featured: t("sort_featured"),
    newest: t("sort_newest"),
    cheapest: t("sort_cheapest"),
    priciest: t("sort_priciest"),
  };
  const groups = [
    [t("in_library"), found.filter(({ game }) => game.isMine)],
    [t("other_games"), found.filter(({ game }) => !game.isMine)],
  ] as const;

  return (
    <div className="shop-filters">
      {gameOptions.length > 0 && (
        <TabMenu
          label={t("filter_game")}
          track="shop_game"
          width={MENU_WIDTH}
          maxHeight={MENU_MAX_HEIGHT}
          open={isGameMenuOpen}
          onOpenChange={(isOpen) => {
            setIsGameMenuOpen(isOpen);
            setGameSearch("");
          }}
          trigger={
            <>
              <small>{t("filter_game")}</small>
              {selected && <GameIcon game={selected.game} size={18} />}
              <span className="shop-filters__game">
                {selected?.game.name ?? t("tab_everything")}
              </span>
              <ChevronDownIcon size={16} />
            </>
          }
        >
          <label className="shop-filters__find">
            <SearchIcon size={14} />
            <input
              ref={(input) => input?.focus()}
              type="text"
              spellCheck={false}
              value={gameSearch}
              placeholder={t("find_game")}
              aria-label={t("find_game")}
              onChange={(event) => setGameSearch(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "ArrowDown" || event.key === "ArrowUp") {
                  event.preventDefault();
                  focusOption(event.currentTarget, event.key);
                } else if (!MENU_KEYS.has(event.key)) {
                  event.stopPropagation();
                }
              }}
            />
          </label>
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
                  <DropdownMenu.Group key={title} aria-label={title}>
                    <TabMenuHeading>{title}</TabMenuHeading>
                    {options.map(({ game, count }) => (
                      <TabMenuRadioItem
                        key={game.slug}
                        value={game.slug}
                        icon={<GameIcon game={game} size={20} />}
                        label={game.name}
                        count={count}
                        trailing={
                          game.isMine && <i className="shop-filters__mine" />
                        }
                      />
                    ))}
                  </DropdownMenu.Group>
                )
            )}
          </TabMenuRadioGroup>
          {found.length === 0 && (
            <p className="shop-filters__none">
              {t("no_game_found", { search: gameSearch.trim() })}
            </p>
          )}
        </TabMenu>
      )}
      <CheckboxField
        label={t("show_owned")}
        checked={filters.showOwned}
        onChange={() => onFiltersChange({ showOwned: !filters.showOwned })}
      />
      {hasFilters && (
        <Button
          theme="outline"
          className="shop-filters__clear"
          onClick={onClear}
        >
          {t("clear_filters")}
        </Button>
      )}
      <output className="shop-filters__count">
        {resultCount !== null && t("results", { count: resultCount })}
      </output>
      <TabMenu
        label={t("sort")}
        trigger={
          <>
            <SortDescIcon size={16} />
            {sortLabels[filters.sort]}
            <ChevronDownIcon size={16} />
          </>
        }
      >
        <TabMenuHeading>{t("sort")}</TabMenuHeading>
        <TabMenuRadioGroup
          value={filters.sort}
          onValueChange={(sort) => onFiltersChange({ sort: sort as ShopSort })}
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
    </div>
  );
}
