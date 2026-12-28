import { useCallback, useEffect, useMemo, useState } from "react";
import { isForSale, type ShopItem } from "../catalogue/shop-model";

const storageKey = (userId: string) => `shop-cart:${userId}`;

const readCart = (userId: string): string[] => {
  try {
    const saved: unknown = JSON.parse(
      localStorage.getItem(storageKey(userId)) ?? "[]"
    );
    return Array.isArray(saved)
      ? saved.filter((id): id is string => typeof id === "string")
      : [];
  } catch {
    return [];
  }
};

const writeCart = (userId: string, ids: readonly string[]) => {
  try {
    localStorage.setItem(storageKey(userId), JSON.stringify(ids));
  } catch {
    return;
  }
};

export function useShopCart(userId: string, items: readonly ShopItem[]) {
  const [ids, setIds] = useState<readonly string[]>(() => readCart(userId));

  useEffect(() => writeCart(userId, ids), [userId, ids]);

  const lines = useMemo(() => {
    const byId = new Map(items.map((item) => [item.id, item]));
    return ids
      .map((id) => byId.get(id))
      .filter((item): item is ShopItem => item !== undefined)
      .filter(isForSale);
  }, [ids, items]);

  const inCart = useMemo(() => new Set(lines.map(({ id }) => id)), [lines]);

  const add = useCallback(
    (id: string) =>
      setIds((current) => (current.includes(id) ? current : [...current, id])),
    []
  );

  const remove = useCallback(
    (id: string) => setIds((current) => current.filter((item) => item !== id)),
    []
  );

  return { lines, inCart, add, remove };
}
