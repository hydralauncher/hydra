import type { WidgetType } from "@renderer/pages/profile/profile-widgets/layout/layout-document";
import {
  matchesSearch,
  toSearchText,
} from "@renderer/pages/profile/profile-widgets/search-text";
import type { ShopFrame, ShopFrameCollection } from "@types";

export const SHOP_KINDS = ["game-widget", "frame", "hydra-widget"] as const;

export type ShopKind = (typeof SHOP_KINDS)[number];

export type ShopTab = "all" | ShopKind;

export const SHOP_TABS: readonly ShopTab[] = ["all", ...SHOP_KINDS];

export const SHOP_SORTS = [
  "featured",
  "newest",
  "cheapest",
  "priciest",
] as const;

export type ShopSort = (typeof SHOP_SORTS)[number];

interface ShopItemBase {
  id: string;
  name: string;
  description: string | null;
  game: string | null;
  price: number | null;
  isOwned: boolean;
  isNew: boolean;
  releasedAt: number;
  searchTexts: readonly string[];
}

export interface ShopFrameItem extends ShopItemBase {
  kind: "frame";
  frame: ShopFrame;
  collection: ShopFrameCollection;
}

export interface ShopWidgetItem extends ShopItemBase {
  kind: "game-widget" | "hydra-widget";
  widget: WidgetType;
  gameName: string | null;
  isCloudOnly: boolean;
  isOnProfile: boolean;
  isSingleton: boolean;
  size: { w: number; h: number };
}

export type ShopItem = ShopFrameItem | ShopWidgetItem;

export const isForSale = (
  item: ShopItem
): item is ShopItem & { price: number } => item.price !== null && !item.isOwned;

export interface ShopFilters {
  tab: ShopTab;
  game: string | null;
  search: string;
  showOwned: boolean;
  sort: ShopSort;
}

const byPrice = (a: ShopItem, b: ShopItem) => (a.price ?? 0) - (b.price ?? 0);

const COMPARE: Readonly<
  Record<ShopSort, ((a: ShopItem, b: ShopItem) => number) | null>
> = {
  featured: null,
  newest: (a, b) => b.releasedAt - a.releasedAt,
  cheapest: byPrice,
  priciest: (a, b) => byPrice(b, a),
};

export function filterItems(
  items: readonly ShopItem[],
  { tab, game, search, showOwned, sort }: ShopFilters
): ShopItem[] {
  const needle = toSearchText(search);
  const shown = items.filter(
    (item) =>
      (tab === "all" || item.kind === tab) &&
      (!game || item.game === game) &&
      (showOwned || !item.isOwned) &&
      (!needle || matchesSearch(needle, item.searchTexts))
  );
  const compare = COMPARE[sort];
  return compare ? shown.sort(compare) : shown;
}

export const totalPrice = (items: readonly ShopItem[]) =>
  items.reduce((sum, item) => sum + (item.price ?? 0), 0);
