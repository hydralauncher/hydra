import { createContext, useContext } from "react";
import type { UserProfile } from "@types";
import type { OverviewResponse } from "@renderer/pages/profile/profile-widgets/layout/overview-api";
import type { Point } from "./cart/cart-flight";
import type { ShopGame } from "./catalogue/shop-games";
import type { ShopItem } from "./catalogue/shop-model";

export interface ShopContextValue {
  items: readonly ShopItem[];
  games: ReadonlyMap<string, ShopGame>;
  overview: OverviewResponse | null;
  profile: Pick<UserProfile, "displayName" | "profileImageUrl">;
  areSavesKnown: boolean;
  coins: number | null;
  inCart: ReadonlySet<string>;
  isBusy: boolean;
  openItem: (item: ShopItem) => void;
  addToCart: (items: readonly ShopItem[], from: Point) => void;
  openCart: () => void;
  removeFromCart: (id: string) => void;
  buy: (items: readonly ShopItem[]) => Promise<void>;
  equip: (key: string | null) => Promise<void>;
  addWidget: (item: ShopItem) => Promise<void>;
  showGame: (slug: string) => void;
}

export const ShopContext = createContext<ShopContextValue | null>(null);

export function useShop() {
  const value = useContext(ShopContext);
  if (!value) throw new Error("useShop needs a ShopContext");
  return value;
}
