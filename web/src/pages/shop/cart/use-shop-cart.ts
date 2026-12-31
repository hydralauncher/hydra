import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { isForSale, type ShopItem } from "../catalogue/shop-model";

const storageKey = (userId: string) => `shop-cart:${userId}`;

const readCart = (userId: string): string[] | null => {
  try {
    const saved: unknown = JSON.parse(
      localStorage.getItem(storageKey(userId)) ?? "[]"
    );
    return Array.isArray(saved)
      ? saved.filter((id): id is string => typeof id === "string")
      : [];
  } catch {
    return null;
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
  const [ids, setIds] = useState<readonly string[]>(
    () => readCart(userId) ?? []
  );
  const idsRef = useRef(ids);

  const show = useCallback((next: readonly string[]) => {
    idsRef.current = next;
    setIds(next);
  }, []);

  const update = useCallback(
    (change: (current: readonly string[]) => readonly string[]) => {
      const next = change(readCart(userId) ?? idsRef.current);
      writeCart(userId, next);
      show(next);
    },
    [show, userId]
  );

  useEffect(() => {
    const sync = ({ key }: StorageEvent) => {
      if (key === null || key === storageKey(userId)) {
        show(readCart(userId) ?? idsRef.current);
      }
    };
    window.addEventListener("storage", sync);
    return () => window.removeEventListener("storage", sync);
  }, [show, userId]);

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
      update((current) => (current.includes(id) ? current : [...current, id])),
    [update]
  );

  const remove = useCallback(
    (id: string) => update((current) => current.filter((item) => item !== id)),
    [update]
  );

  return { lines, inCart, add, remove };
}
