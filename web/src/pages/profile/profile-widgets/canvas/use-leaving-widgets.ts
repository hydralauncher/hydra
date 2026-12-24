import {
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type RefObject,
} from "react";
import type { LayoutWidget } from "../layout/layout-document";
import { createBreakUp } from "./break-up";
import type { DotField } from "./dot-field";
import { prefersReducedMotion } from "./drop-motion";

/** The time between two widgets that go together, and its limit for them all. */
const STAGGER_MS = 85;
const MAX_STAGGER_MS = 400;

const idsOf = (widgets: readonly LayoutWidget[]) =>
  new Set(widgets.map(({ id }) => id));

/** Keeps the removed widgets in their old places among the others. */
const withLeaving = (
  before: readonly LayoutWidget[],
  widgets: readonly LayoutWidget[]
) => {
  const here = idsOf(widgets);
  const list = [...widgets];
  before.forEach((widget, index) => {
    if (!here.has(widget.id)) list.splice(index, 0, widget);
  });
  return list;
};

const inReadingOrder = (widgets: readonly LayoutWidget[]) =>
  [...widgets].sort((a, b) => a.pos.row - b.pos.row || a.pos.col - b.pos.col);

const staggerOf = (count: number) =>
  Math.min(STAGGER_MS, MAX_STAGGER_MS / Math.max(1, count - 1));

interface LeavingOptions {
  gridRef: RefObject<HTMLDivElement | null>;
  fieldRef: RefObject<DotField | null>;
  enabled: boolean;
  widgets: readonly LayoutWidget[];
  onLeave: (id: string) => void;
}

/**
 * Keeps removed widgets on the page until they have broken up into dots, and
 * brings them back the same way when the removal is undone.
 */
export function useLeavingWidgets({
  gridRef,
  fieldRef,
  enabled,
  widgets,
  onLeave,
}: Readonly<LeavingOptions>) {
  const isOn = enabled && !prefersReducedMotion();
  const [saved, setSaved] = useState({ widgets, isOn, list: widgets });
  let current = saved;
  if (saved.widgets !== widgets || saved.isOn !== isOn) {
    const list =
      isOn && saved.isOn ? withLeaving(saved.list, widgets) : widgets;
    current = { widgets, isOn, list };
    setSaved(current);
  }
  const { list } = current;

  const breakUp = useRef<ReturnType<typeof createBreakUp> | null>(null);
  const removed = useRef(new Set<string>());
  const onLeaveRef = useRef(onLeave);
  onLeaveRef.current = onLeave;

  useLayoutEffect(() => {
    const grid = gridRef.current;
    if (!isOn || !grid) return;
    const motion = createBreakUp(grid, () => fieldRef.current);
    breakUp.current = motion;
    return () => {
      motion.dispose();
      breakUp.current = null;
    };
  }, [isOn, gridRef, fieldRef]);

  useLayoutEffect(() => {
    const motion = breakUp.current;
    const here = idsOf(widgets);
    const back = widgets.filter(({ id }) => removed.current.delete(id));
    if (!motion) return;
    const leaving = list.filter(
      ({ id }) => !here.has(id) && !removed.current.has(id)
    );

    const backStagger = staggerOf(back.length);
    inReadingOrder(back).forEach(({ id }, index) =>
      motion.comeBack(id, index * backStagger)
    );
    const stagger = staggerOf(leaving.length);
    inReadingOrder(leaving).forEach(({ id }, index) => {
      removed.current.add(id);
      onLeaveRef.current(id);
      motion.leave(id, index * stagger, () =>
        setSaved((state) =>
          state.widgets.some((widget) => widget.id === id)
            ? state
            : { ...state, list: state.list.filter((w) => w.id !== id) }
        )
      );
    });
  }, [isOn, list, widgets]);

  const leavingIds = useMemo(() => {
    const here = idsOf(widgets);
    return new Set(list.map(({ id }) => id).filter((id) => !here.has(id)));
  }, [list, widgets]);

  return { list, leavingIds };
}
