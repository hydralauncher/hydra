import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type RefObject,
} from "react";
import {
  GRID_COLUMNS,
  type GridRect,
  type PlacedWidget,
} from "../layout/grid-model";
import { ROW_GAP, ROW_HEIGHT } from "./canvas-constants";
import {
  TRAY_WIDTH,
  clampTray,
  covers,
  placeBeside,
  placeTray,
  type AreaRect,
  type AreaSize,
  type TraySide,
} from "./tray-placement";

export interface TrayBox extends AreaRect {
  side: TraySide;
  by: "auto" | "hand";
  glide: boolean;
}

interface TrayPlacementOptions {
  gridRef: RefObject<HTMLDivElement | null>;
  layerRef: RefObject<HTMLDivElement | null>;
  scrollAhead: RefObject<number>;
  placed: readonly PlacedWidget[];
  content: string | null;
  keep: GridRect | null;
  media: "avatar" | "banner" | null;
  isDragging: boolean;
}

const sizeOf = (layer: HTMLElement): AreaSize => ({
  width: layer.clientWidth,
  height: layer.clientHeight,
});

export function useTrayPlacement(options: Readonly<TrayPlacementOptions>) {
  const { layerRef, content, keep, media, isDragging } = options;
  const isMedia = media !== null;
  const [box, setBox] = useState<TrayBox | null>(null);
  const latest = useRef({ ...options, box });
  latest.current = { ...options, box };

  const toArea = useCallback((rect: GridRect, scrollBy = 0) => {
    const grid = latest.current.gridRef.current?.getBoundingClientRect();
    const layer = latest.current.layerRef.current?.getBoundingClientRect();
    if (!grid || !layer) return null;
    const step = (grid.width + ROW_GAP) / GRID_COLUMNS;
    return {
      x: grid.left - layer.left + (rect.col - 1) * step,
      y:
        grid.top -
        layer.top +
        (rect.row - 1) * (ROW_HEIGHT + ROW_GAP) -
        scrollBy,
      w: rect.w * step - ROW_GAP,
      h: rect.h * (ROW_HEIGHT + ROW_GAP) - ROW_GAP,
    };
  }, []);

  const place = useCallback(
    (rect: GridRect | null, glide: boolean, scrollBy = 0) => {
      const layer = latest.current.layerRef.current;
      if (!layer) return;
      const { media } = latest.current;
      if (media) {
        const tools = document
          .querySelector('[data-media="banner"]')
          ?.getBoundingClientRect();
        const below = tools
          ? tools.bottom - layer.getBoundingClientRect().top
          : 0;
        const spot = placeBeside(sizeOf(layer), below, media);
        setBox({ ...spot, w: TRAY_WIDTH, by: "auto", glide });
        return;
      }
      const widgets = latest.current.placed
        .map((widget) => toArea(widget, scrollBy))
        .filter((widget): widget is AreaRect => widget !== null);
      const spot = placeTray(
        sizeOf(layer),
        widgets,
        rect && toArea(rect, scrollBy)
      );
      setBox({ ...spot, w: TRAY_WIDTH, by: "auto", glide });
    },
    [toArea]
  );

  const keepOff = useCallback(
    (rect: GridRect, scrollBy = 0) => {
      const current = latest.current.box;
      const kept = toArea(rect, scrollBy);
      if (!current || !kept || !covers(current, kept)) return;
      place(rect, true, scrollBy);
    },
    [place, toArea]
  );

  const setByHand = useCallback(
    (rect: AreaRect) =>
      setBox(
        (current) =>
          current && { ...current, ...rect, by: "hand", glide: false }
      ),
    []
  );

  const isOpen = content !== null;
  const keepKey = keep && `${keep.col},${keep.row},${keep.w},${keep.h}`;

  useLayoutEffect(() => {
    if (!isOpen) {
      setBox(null);
      return;
    }
    const { box: current, keep: rect, scrollAhead } = latest.current;
    if (!current) place(rect, false);
    else if (isMedia) place(null, true);
    else if (rect && !isDragging) keepOff(rect, scrollAhead.current);
  }, [isOpen, content, keepKey, isMedia, isDragging, place, keepOff]);

  useEffect(() => {
    const layer = layerRef.current;
    if (!isOpen || !layer) return;
    let known = sizeOf(layer);
    const observer = new ResizeObserver(() => {
      const size = sizeOf(layer);
      if (size.width === known.width && size.height === known.height) return;
      known = size;
      const { box: current, keep: rect } = latest.current;
      if (current?.by === "hand") {
        setBox({ ...current, ...clampTray(size, current), glide: false });
      } else {
        place(rect, false);
      }
    });
    observer.observe(layer);
    return () => observer.disconnect();
  }, [isOpen, layerRef, place]);

  return { box, setByHand, keepOff };
}
