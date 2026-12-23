import { useEffect, useRef } from "react";

const getCards = () => [
  ...document.querySelectorAll<HTMLElement>("[data-capture]"),
];

export const findCard = (key: string) =>
  getCards().find((card) => card.dataset.capture === key);

const findClosestCard = (key: string, order: string[]) => {
  const index = order.indexOf(key);
  return [
    key,
    ...order.slice(index + 1),
    ...order.slice(0, Math.max(0, index)).reverse(),
  ]
    .map(findCard)
    .find(Boolean);
};

export function useCaptureFocus(viewedKey: string | null, items: unknown) {
  const viewedRef = useRef<string | null>(null);
  const placeRef = useRef<{ key: string; order: string[] } | null>(null);

  useEffect(() => {
    if (!viewedKey) return;
    viewedRef.current = viewedKey;
    const order = getCards().map((card) => card.dataset.capture ?? "");
    if (order.includes(viewedKey)) placeRef.current = { key: viewedKey, order };
  }, [items, viewedKey]);

  useEffect(() => {
    if (viewedKey || !viewedRef.current) return;

    const frame = requestAnimationFrame(() => {
      const viewed = viewedRef.current;
      const place = placeRef.current;
      viewedRef.current = null;
      placeRef.current = null;
      if (!viewed || !place) return;

      const target =
        findCard(viewed) ??
        findClosestCard(place.key, place.order) ??
        document.querySelector<HTMLElement>(
          ".captures :is(.showcase-toolbar, .showcase-chips) :is(button, a)"
        ) ??
        document.querySelector<HTMLElement>(".showcase-tabs__tab--active");
      target?.focus();
    });
    return () => cancelAnimationFrame(frame);
  }, [viewedKey]);
}
