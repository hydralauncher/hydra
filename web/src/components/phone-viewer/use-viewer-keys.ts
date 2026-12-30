import { useEffect, useRef, type RefObject } from "react";
import { moveFocusWithinContainer } from "@renderer/hooks/use-focus-trap";
import {
  hasShortcutModifier,
  isEditableTarget,
} from "@renderer/pages/game-details/gallery-slider/gallery-shortcuts";

const isOnTop = (dialog: HTMLElement | null) => {
  const openDialogs = document.querySelectorAll(
    '[role="dialog"], dialog[open]'
  );
  return Boolean(dialog?.contains(openDialogs[openDialogs.length - 1]));
};

interface ViewerKeysOptions {
  dialogRef: RefObject<HTMLElement | null>;
  rootRef: RefObject<HTMLElement | null>;
  isLocked: boolean;
  onEscape: () => void;
  onTab: () => void;
  onStep: (step: number) => void;
  onEdge: (edge: "first" | "last") => void;
}

export function useViewerKeys(options: ViewerKeysOptions) {
  const latestRef = useRef(options);
  latestRef.current = options;
  const { dialogRef, rootRef } = options;

  useEffect(() => {
    const previouslyFocused = document.activeElement;
    rootRef.current?.focus({ preventScroll: true });
    return () => {
      if (previouslyFocused instanceof HTMLElement) {
        previouslyFocused.focus({ preventScroll: true });
      }
    };
  }, [rootRef]);

  useEffect(() => {
    const pictureKeys: Record<string, () => void> = {
      ArrowLeft: () => latestRef.current.onStep(-1),
      ArrowRight: () => latestRef.current.onStep(1),
      PageUp: () => latestRef.current.onStep(-1),
      PageDown: () => latestRef.current.onStep(1),
      Home: () => latestRef.current.onEdge("first"),
      End: () => latestRef.current.onEdge("last"),
    };

    const moveFocus = (event: KeyboardEvent) => {
      const root = rootRef.current;
      if (!root) return;
      latestRef.current.onTab();
      moveFocusWithinContainer(
        root.querySelector<HTMLElement>("[data-viewer-sheet]:not([hidden])") ??
          root,
        event.shiftKey
      );
    };

    const findAction = (event: KeyboardEvent) => {
      if (event.key === "Tab") return () => moveFocus(event);
      if (hasShortcutModifier(event) || isEditableTarget(event.target)) {
        return undefined;
      }
      if (event.key === "Escape") return latestRef.current.onEscape;
      return latestRef.current.isLocked ? undefined : pictureKeys[event.key];
    };

    const onKeyDown = (event: KeyboardEvent) => {
      if (!isOnTop(dialogRef.current)) return;
      const action = findAction(event);
      if (!action) return;
      event.preventDefault();
      event.stopPropagation();
      action();
    };

    const onTypingEscape = (event: KeyboardEvent) => {
      const isTyping = event.key === "Escape" && isEditableTarget(event.target);
      if (isTyping && isOnTop(dialogRef.current)) latestRef.current.onEscape();
    };

    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("keydown", onTypingEscape);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("keydown", onTypingEscape);
    };
  }, [dialogRef, rootRef]);
}
