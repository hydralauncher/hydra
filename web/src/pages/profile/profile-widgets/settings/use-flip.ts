import { useLayoutEffect, useRef } from "react";
import type { RefObject } from "react";
import { useReducedMotion } from "@renderer/hooks/use-reduced-motion";
import { ROW_EASE } from "./use-row-drag";

const MOVING_CLASS = "sortable-list__row--moving";

const sameKeys = (prev: Map<string, number>, next: Map<string, number>) =>
  prev.size === next.size && [...next.keys()].every((key) => prev.has(key));

export function useFlip(listRef: RefObject<HTMLElement | null>) {
  const isReducedMotion = useReducedMotion();
  const tops = useRef(new Map<string, number>());
  const skipNext = useRef(false);

  useLayoutEffect(() => {
    const list = listRef.current;
    if (!list) return;
    const rows = [...list.children] as HTMLElement[];
    const next = new Map(
      rows.map((row) => [row.dataset.key ?? "", row.offsetTop])
    );
    const prev = tops.current;
    tops.current = next;
    const skip = skipNext.current;
    skipNext.current = false;
    if (skip || isReducedMotion || !sameKeys(prev, next)) return;

    const moved = rows.flatMap((row) => {
      const key = row.dataset.key ?? "";
      const delta = (prev.get(key) ?? 0) - (next.get(key) ?? 0);
      return delta ? [{ row, delta }] : [];
    });
    if (!moved.length) return;

    const lead = moved.reduce((far, item) =>
      Math.abs(item.delta) > Math.abs(far.delta) ? item : far
    );
    lead.row.classList.add(MOVING_CLASS);
    moved.forEach(({ row, delta }) => {
      row.style.transition = "none";
      row.style.transform = `translateY(${delta}px)`;
    });
    void list.offsetHeight;
    moved.forEach(({ row }) => {
      row.style.transition = ROW_EASE;
      row.style.transform = "";
      row.addEventListener(
        "transitionend",
        () => {
          row.style.transition = "";
          row.classList.remove(MOVING_CLASS);
        },
        { once: true }
      );
    });
  });

  return skipNext;
}
