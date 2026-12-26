import { createContext, useCallback, useContext } from "react";
import type { PointerEvent as ReactPointerEvent } from "react";
import {
  TIP_TARGET_ATTRIBUTE,
  enterTarget,
  hideTip,
  isMissedEntry,
  leaveTarget,
  moveTip,
  showTip,
} from "./cursor-tip-store";
import type { TipContent } from "./tip-content";

export const TipEnabledContext = createContext(true);

type TipSource = TipContent | ((element: Element) => TipContent | null) | null;

export const whenClamped =
  (text: string) =>
  (element: Element): TipContent | null =>
    element.scrollHeight > element.clientHeight + 1 ||
    element.scrollWidth > element.clientWidth + 1
      ? { kind: "text", text }
      : null;

export function useTip() {
  const isEnabled = useContext(TipEnabledContext);

  return useCallback(
    (source: TipSource) => {
      const enter = (event: ReactPointerEvent<Element>) => {
        enterTarget(event.currentTarget);
        if (!isEnabled || !source) return;
        const content =
          typeof source === "function" ? source(event.currentTarget) : source;
        if (content) showTip(content, event);
      };
      return {
        [TIP_TARGET_ATTRIBUTE]: "",
        onPointerEnter: enter,
        onPointerMove: (event: ReactPointerEvent<Element>) => {
          if (isMissedEntry(event.currentTarget, event.target)) enter(event);
          else moveTip(event);
        },
        onPointerLeave: () => {
          leaveTarget();
          hideTip();
        },
      };
    },
    [isEnabled]
  );
}
