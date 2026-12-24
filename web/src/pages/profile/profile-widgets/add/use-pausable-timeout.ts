import { useEffect, useRef } from "react";

export function usePausableTimeout(
  run: () => void,
  { id, duration, paused }: { id: number; duration: number; paused: boolean }
) {
  const remaining = useRef(duration);

  useEffect(() => {
    remaining.current = duration;
  }, [id, duration]);

  useEffect(() => {
    if (paused) return undefined;
    const startedAt = performance.now();
    const timer = window.setTimeout(run, remaining.current);
    return () => {
      window.clearTimeout(timer);
      remaining.current -= performance.now() - startedAt;
    };
  }, [id, duration, paused, run]);
}
