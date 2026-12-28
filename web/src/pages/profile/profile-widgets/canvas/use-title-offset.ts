import { useCallback, useLayoutEffect, useRef, type RefObject } from "react";
import type { LayoutWidget } from "../layout/layout-document";
import { isSwell } from "./edit-wave";
import { fitTitles, titleName } from "./title-offset";

const FRAME = ".widget-frame";
const HELD = ".widget-frame--lift, .widget-frame--sizing";

const motionsOf = (frame: HTMLElement) =>
  (frame.getAnimations?.() ?? []).filter(
    (motion) => !(motion instanceof CSSTransition) && !isSwell(motion)
  );

interface TitleOffsetOptions {
  gridRef: RefObject<HTMLDivElement | null>;
  enabled: boolean;
  narrow: boolean;
  widgets: readonly LayoutWidget[];
  highlightColor: string;
}

export function useTitleOffset({
  gridRef,
  enabled,
  narrow,
  widgets,
  highlightColor,
}: Readonly<TitleOffsetOptions>) {
  const names = useRef<ResizeObserver | null>(null);

  const fit = useCallback(
    (frames: Iterable<HTMLElement>) => {
      const ready = [...frames].filter((frame) => {
        if (!frame.isConnected || frame.matches(HELD)) return false;
        const motions = motionsOf(frame);
        if (motions.length === 0) return true;
        void Promise.allSettled(motions.map((motion) => motion.finished)).then(
          () => names.current && fit([frame])
        );
        return false;
      });
      fitTitles(ready, !narrow);
      for (const frame of ready) {
        const name = titleName(frame);
        if (name) names.current?.observe(name);
      }
    },
    [narrow]
  );

  const fitAll = useCallback(
    () => fit(gridRef.current?.querySelectorAll<HTMLElement>(FRAME) ?? []),
    [fit, gridRef]
  );

  useLayoutEffect(() => {
    const grid = gridRef.current;
    if (!enabled || !grid) return;
    const fitAround = (nodes: Iterable<Node>) => {
      const frames = new Set<HTMLElement>();
      for (const node of nodes) {
        const el = node instanceof Element ? node : node.parentElement;
        const frame = el?.closest<HTMLElement>(FRAME);
        if (frame) frames.add(frame);
      }
      if (frames.size) fit(frames);
    };
    const sizes = new ResizeObserver((entries) =>
      fitAround(entries.map((entry) => entry.target))
    );
    const changes = new MutationObserver((records) =>
      fitAround(
        records.flatMap(({ target, addedNodes }) => [target, ...addedNodes])
      )
    );
    names.current = sizes;
    changes.observe(grid, {
      subtree: true,
      childList: true,
      characterData: true,
      attributeFilter: ["class"],
    });
    document.fonts?.addEventListener("loadingdone", fitAll);
    return () => {
      names.current = null;
      sizes.disconnect();
      changes.disconnect();
      document.fonts?.removeEventListener("loadingdone", fitAll);
    };
  }, [enabled, gridRef, fit, fitAll]);

  useLayoutEffect(() => {
    if (enabled) fitAll();
  }, [enabled, fitAll, widgets, highlightColor]);
}
