import { useCallback, useEffect, useRef, useState } from "react";
import type { ToastState } from "./canvas-toast";

const TOAST_MS = 5000;
const PROBLEM_MS = { error: 8000, conflict: 15000 };

export function useCanvasToast() {
  const [toast, setToast] = useState<ToastState | null>(null);
  const timer = useRef<number | undefined>(undefined);

  const show = useCallback((next: Omit<ToastState, "id">, duration: number) => {
    window.clearTimeout(timer.current);
    setToast((current) => ({ id: (current?.id ?? 0) + 1, ...next }));
    timer.current = window.setTimeout(() => setToast(null), duration);
  }, []);

  const say = useCallback(
    (text: string, undo = false) => show({ text, undo }, TOAST_MS),
    [show]
  );

  const sayProblem = useCallback(
    (text: string, problem: keyof typeof PROBLEM_MS) =>
      show({ text, undo: false, problem }, PROBLEM_MS[problem]),
    [show]
  );

  const hide = useCallback(() => {
    window.clearTimeout(timer.current);
    setToast(null);
  }, []);

  useEffect(() => () => window.clearTimeout(timer.current), []);

  return { toast, say, sayProblem, hide };
}
