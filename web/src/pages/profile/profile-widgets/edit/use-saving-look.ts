import { useEffect, useRef, useState } from "react";

const SAVING_AFTER_MS = 400;

interface BarFigures {
  usedRows: number;
  overlapCount: number;
}

export function useSavingLook(isSaving: boolean, now: BarFigures) {
  const [isLong, setIsLong] = useState(false);
  const isShownSaving = isSaving && isLong;
  const before = useRef(now);
  if (!isSaving || isShownSaving) before.current = now;

  useEffect(() => {
    if (!isSaving) return;
    const timer = window.setTimeout(() => setIsLong(true), SAVING_AFTER_MS);
    return () => {
      window.clearTimeout(timer);
      setIsLong(false);
    };
  }, [isSaving]);

  return { ...before.current, isShownSaving };
}
