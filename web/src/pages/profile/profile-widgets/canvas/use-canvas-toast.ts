import { useCallback, useEffect, useRef, useState } from "react";
import type { ToastState } from "./canvas-toast";

const TOAST_MS = 5000;

export function useCanvasToast() {
  const [toast, setToast] = useState<ToastState | null>(null);
  const timer = useRef<number | undefined>(undefined);

  const say = useCallback((text: string, undo = false) => {
    window.clearTimeout(timer.current);
    setToast((current) => ({ id: (current?.id ?? 0) + 1, text, undo }));
    timer.current = window.setTimeout(() => setToast(null), TOAST_MS);
  }, []);

  const hide = useCallback(() => {
    window.clearTimeout(timer.current);
    setToast(null);
  }, []);

  useEffect(() => () => window.clearTimeout(timer.current), []);

  return { toast, say, hide };
}
