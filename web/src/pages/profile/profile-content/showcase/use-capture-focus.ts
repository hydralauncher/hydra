import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { Capture } from "./capture-model";

const GIVE_UP_AFTER_MS = 5000;
const USER_ACTIONS = ["keydown", "pointerdown", "wheel"] as const;
const PASSIVE_KEYS = ["Escape", "Shift", "Control", "Alt", "Meta"];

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

interface ViewedPlace {
  key: string;
  order: string[];
}

const focusViewedCard = (closedKey: string, place: ViewedPlace) => {
  const target =
    findCard(closedKey) ??
    findClosestCard(place.key, place.order) ??
    document.querySelector<HTMLElement>(
      ".captures :is(.showcase-toolbar, .showcase-chips) :is(button, a)"
    ) ??
    document.querySelector<HTMLElement>(".showcase-tabs__tab--active");
  target?.focus();
};

interface CaptureFocusOptions {
  viewedKey: string | null;
  items: Capture[];
  loadedItems: Capture[];
  canLoadMore: boolean;
  isLoading: boolean;
}

export function useCaptureFocus({
  viewedKey,
  items,
  loadedItems,
  canLoadMore,
  isLoading,
}: CaptureFocusOptions) {
  const viewedRef = useRef<string | null>(null);
  const placeRef = useRef<ViewedPlace | null>(null);
  const [closedKey, setClosedKey] = useState<string | null>(null);
  const [hasGivenUp, setHasGivenUp] = useState(false);
  const isKeyIn = (list: Capture[]) =>
    list.some((capture) => capture.key === closedKey);
  const isCardComing =
    closedKey !== null &&
    !hasGivenUp &&
    canLoadMore &&
    !isKeyIn(items) &&
    isKeyIn(loadedItems);
  const isWaiting = isCardComing || (isLoading && !hasGivenUp);

  useEffect(() => {
    if (!viewedKey) return;
    const order = getCards().map((card) => card.dataset.capture ?? "");
    if (order.includes(viewedKey)) placeRef.current = { key: viewedKey, order };
  }, [items, viewedKey]);

  useLayoutEffect(() => {
    if (viewedKey) {
      viewedRef.current = viewedKey;
      setClosedKey(null);
    } else if (viewedRef.current) {
      setClosedKey(viewedRef.current);
      viewedRef.current = null;
    }
  }, [viewedKey]);

  useLayoutEffect(() => {
    if (!closedKey) return;

    setHasGivenUp(false);
    const cancel = (event: Event) => {
      if (event instanceof KeyboardEvent) {
        if (PASSIVE_KEYS.includes(event.key)) return;
        if (event.key === "Tab" && placeRef.current) {
          focusViewedCard(closedKey, placeRef.current);
        }
      }
      placeRef.current = null;
      setClosedKey(null);
    };
    const timeout = setTimeout(() => setHasGivenUp(true), GIVE_UP_AFTER_MS);
    for (const action of USER_ACTIONS) window.addEventListener(action, cancel);
    return () => {
      clearTimeout(timeout);
      for (const action of USER_ACTIONS) {
        window.removeEventListener(action, cancel);
      }
    };
  }, [closedKey]);

  useEffect(() => {
    if (!closedKey || isWaiting) return;

    const frame = requestAnimationFrame(() => {
      const place = placeRef.current;
      placeRef.current = null;
      setClosedKey(null);
      if (place) focusViewedCard(closedKey, place);
    });
    return () => cancelAnimationFrame(frame);
  }, [closedKey, isWaiting]);

  return isCardComing;
}
