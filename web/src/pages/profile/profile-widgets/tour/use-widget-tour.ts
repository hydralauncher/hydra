import { useCallback, useEffect, useRef, useState } from "react";
import { readingOrder } from "../layout/grid-model";
import { toPlaced, type LayoutWidget } from "../layout/layout-document";
import { widgetSpec } from "../registry/widget-registry";

const SEEN_KEY = "hydra-widgets-tour";
const SEEN = "1";

export type TourStep = "move" | "resize" | "edit" | "color" | "add";

const BAR_STEPS: readonly TourStep[] = ["color", "add"];

export interface Tour {
  steps: readonly TourStep[];
  index: number;
  widgetId: string | null;
  isAskedFor: boolean;
}

let isSeenHere = false;

const isSeen = () => {
  if (isSeenHere) return true;
  try {
    return window.localStorage.getItem(SEEN_KEY) === SEEN;
  } catch {
    return false;
  }
};

const remember = () => {
  isSeenHere = true;
  try {
    window.localStorage.setItem(SEEN_KEY, SEEN);
  } catch {
    return;
  }
};

const hasCorner = (type: LayoutWidget["type"]) =>
  widgetSpec(type).sizes.length > 1;

function createTour(
  widgets: readonly LayoutWidget[],
  isAskedFor: boolean
): Tour {
  const order = readingOrder(widgets.map(toPlaced));
  const types = new Map(widgets.map((widget) => [widget.id, widget.type]));
  const typeOf = (id: string) => types.get(id) as LayoutWidget["type"];
  const shown =
    order.find(
      ({ id }) => hasCorner(typeOf(id)) && !widgetSpec(typeOf(id)).statsGame
    ) ?? order[0];
  const widgetSteps: TourStep[] = shown
    ? hasCorner(typeOf(shown.id))
      ? ["move", "resize", "edit"]
      : ["move", "edit"]
    : [];
  return {
    steps: [...widgetSteps, ...BAR_STEPS],
    index: 0,
    widgetId: shown?.id ?? null,
    isAskedFor,
  };
}

interface WidgetTourOptions {
  isReady: boolean;
  narrow: boolean;
  widgets: readonly LayoutWidget[];
  onStart: () => void;
}

export function useWidgetTour(options: Readonly<WidgetTourOptions>) {
  const { isReady, narrow } = options;
  const [tour, setTour] = useState<Tour | null>(null);
  const latest = useRef(options);
  latest.current = options;

  const start = useCallback((isAskedFor: boolean) => {
    latest.current.onStart();
    setTour(createTour(latest.current.widgets, isAskedFor));
  }, []);

  useEffect(() => {
    const { narrow: isNarrow, widgets } = latest.current;
    if (isReady && !isNarrow && widgets.length > 0 && !isSeen()) start(false);
  }, [isReady, start]);

  useEffect(() => {
    if (!isReady || narrow) setTour(null);
  }, [isReady, narrow]);

  const end = useCallback(() => {
    remember();
    setTour(null);
  }, []);

  const next = useCallback(() => {
    if (!tour) return;
    if (tour.index + 1 < tour.steps.length) {
      setTour({ ...tour, index: tour.index + 1 });
    } else {
      end();
    }
  }, [tour, end]);

  const showTips = useCallback(() => start(true), [start]);

  return { tour, showTips, next, end };
}
