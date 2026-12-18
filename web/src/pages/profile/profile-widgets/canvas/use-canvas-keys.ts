import { useEffect, useRef } from "react";

const ARROWS: Record<string, [number, number]> = {
  ArrowLeft: [-1, 0],
  ArrowRight: [1, 0],
  ArrowUp: [0, -1],
  ArrowDown: [0, 1],
};

interface CanvasKeysOptions {
  enabled: boolean;
  selectedIds: readonly string[];
  onUndo: () => void;
  onRedo: () => void;
  onNudge: (id: string, dx: number, dy: number) => void;
  onRemove: (ids: readonly string[]) => void;
  onEscape: () => void;
}

export function useCanvasKeys(options: CanvasKeysOptions) {
  const ref = useRef(options);
  ref.current = options;

  useEffect(() => {
    if (!options.enabled) return;
    const onKey = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      if (target && ["INPUT", "TEXTAREA"].includes(target.tagName)) return;
      const { selectedIds, onUndo, onRedo, onNudge, onRemove, onEscape } =
        ref.current;
      const mod = event.ctrlKey || event.metaKey;
      const key = event.key.toLowerCase();
      if (mod && (key === "z" || key === "y")) {
        event.preventDefault();
        if (key === "y" || event.shiftKey) onRedo();
        else onUndo();
        return;
      }
      if (event.key === "Escape") {
        onEscape();
        return;
      }
      if (!selectedIds.length) return;
      if (key === "delete" || key === "backspace") {
        event.preventDefault();
        onRemove(selectedIds);
        return;
      }
      const arrow = ARROWS[event.key];
      if (arrow && selectedIds.length === 1) {
        event.preventDefault();
        onNudge(selectedIds[0], arrow[0], arrow[1]);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [options.enabled]);
}
