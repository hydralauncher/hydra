import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";

const LEVELS = [0, 1, 2, 3] as const;
const SIDE_MARGIN = 24;
const COMPACT_SIDE_MARGIN = 12;
const WIDGET_GAP = 12;

function clearsWidgets(bar: HTMLElement) {
  const grid = document.querySelector(".widget-canvas__grid");
  const island = bar.querySelector(".edit-bar__island");
  if (!grid || !island) return false;
  const { left } = bar.getBoundingClientRect();
  const { width } = island.getBoundingClientRect();
  return left + width + WIDGET_GAP <= grid.getBoundingClientRect().left;
}

export function useBarFit(compact: boolean, content: string) {
  const ref = useRef<HTMLDivElement>(null);
  const [fit, setFit] = useState(0);

  const measure = useCallback(() => {
    const bar = ref.current;
    const area = bar?.closest<HTMLElement>(".edit-layer");
    if (!bar || !area) return;
    const margin = compact ? COMPACT_SIDE_MARGIN : SIDE_MARGIN;
    const allowed = area.clientWidth - margin * 2;
    let level = 0;
    bar.style.width = "max-content";
    for (level of LEVELS) {
      bar.dataset.fit = String(level);
      if (bar.offsetWidth <= allowed) break;
    }
    bar.style.width = "";
    if (level === 0 && !compact && !clearsWidgets(bar)) {
      bar.dataset.fit = "1";
      if (clearsWidgets(bar)) level = 1;
      else bar.dataset.fit = "0";
    }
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
