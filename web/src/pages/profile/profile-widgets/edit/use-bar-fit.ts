import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";

const LEVELS = [0, 1, 2, 3, 4, 5, 6, 7] as const;
const COMPACT_LEVELS = [0, 3, 6] as const;
const SIDE_MARGIN = 24;
const COMPACT_SIDE_MARGIN = 12;

export function useBarFit(compact: boolean, content: string) {
  const ref = useRef<HTMLDivElement>(null);
  const [fit, setFit] = useState(0);

  const measure = useCallback(() => {
    const bar = ref.current;
    const area = bar?.closest<HTMLElement>(".edit-layer");
    if (!bar || !area) return;
    const margin = compact ? COMPACT_SIDE_MARGIN : SIDE_MARGIN;
    const allowed = area.clientWidth - margin * 2;
    const levels = compact ? COMPACT_LEVELS : LEVELS;
    let level = 0;
    bar.style.width = "max-content";
    for (level of levels) {
      bar.dataset.fit = String(level);
      if (bar.offsetWidth <= allowed) break;
    }
    bar.style.width = "";
    setFit(level);
  }, [compact]);

  useLayoutEffect(measure, [measure, content]);

  useEffect(() => {
    const area = ref.current?.closest(".edit-layer");
    if (!area) return;
    const observer = new ResizeObserver(measure);
    observer.observe(area);
    document.fonts?.addEventListener("loadingdone", measure);
    return () => {
      observer.disconnect();
      document.fonts?.removeEventListener("loadingdone", measure);
    };
  }, [measure]);

  return { ref, fit };
}
