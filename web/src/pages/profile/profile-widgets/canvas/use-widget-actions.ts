import { useCallback, useMemo } from "react";
import { useTranslation } from "react-i18next";
import {
  GRID_COLUMNS,
  nearestFree,
  packInOrder,
  readingOrder,
  sizeLabel,
  type GridRect,
  type WidgetSize,
} from "../layout/grid-model";
import { makeRoom, type RoomChange } from "../layout/make-room";
import {
  repairLayout,
  toPlaced,
  withRect,
  type LayoutWidget,
  type WidgetSettings,
  type WidgetType,
} from "../layout/layout-document";
import { maxRows } from "../layout/layout-rules";
import {
  createWidget,
  fitRect,
  hasWidgetSlot,
  type CellTarget,
} from "../layout/widget-placement";
import { widgetSpec } from "../registry/widget-registry";

export type { CellTarget };

interface WidgetActionsOptions {
  widgets: readonly LayoutWidget[];
  commitWidgets: (widgets: readonly LayoutWidget[]) => void;
  say: (text: string, undo?: boolean) => void;
  onAdded: (id: string) => void;
}

export const arrange = (
  widgets: readonly LayoutWidget[],
  rects: ReadonlyMap<string, GridRect>
): readonly LayoutWidget[] => {
  if (rects.size === 0) return widgets;
  return widgets.map((widget) => {
    const rect = rects.get(widget.id);
    return rect ? withRect(widget, rect) : widget;
  });
};

export function useWidgetActions({
  widgets,
  commitWidgets,
  say,
  onAdded,
}: WidgetActionsOptions) {
  const { t } = useTranslation("user_profile");
  const placed = useMemo(() => widgets.map(toPlaced), [widgets]);
  const nameOf = useCallback(
    (type: WidgetType) => t(`widget_${type}_name`),
    [t]
  );

  const planFor = useCallback(
    (id: string | null, rect: GridRect, change: RoomChange) =>
      makeRoom({ placed, id, rect, change, maxRows: maxRows() }),
    [placed]
  );

  const add = useCallback(
    (type: WidgetType, at: GridRect | CellTarget | null): string | null => {
      const spec = widgetSpec(type);
      if (spec.singleton && widgets.some((w) => w.type === type)) return null;
      const isDrop = at !== null && "w" in at;
      if (isDrop && hasWidgetSlot(placed)) {
        const plan = planFor(null, at, "add");
        if (!plan) {
          say(t("widgets_no_free_spot", { size: sizeLabel(at.w, at.h) }));
          return null;
        }
        const dropped = createWidget(type, plan.rect);
        commitWidgets([...arrange(widgets, plan.moved), dropped]);
        onAdded(dropped.id);
        say(t("widgets_added", { name: nameOf(type) }), true);
        return dropped.id;
      }
      const rect =
        isDrop || !hasWidgetSlot(placed)
          ? null
          : fitRect(placed, spec.sizes, at);
      if (!rect) {
        say(t("widgets_no_room"));
        return null;
      }
      const widget = createWidget(type, rect);
      commitWidgets([...widgets, widget]);
      onAdded(widget.id);
      say(t("widgets_added", { name: nameOf(type) }), true);
      return widget.id;
    },
    [commitWidgets, nameOf, onAdded, placed, planFor, say, t, widgets]
  );

  const updateRect = useCallback(
    (id: string, rect: GridRect) =>
      commitWidgets(widgets.map((w) => (w.id === id ? withRect(w, rect) : w))),
    [commitWidgets, widgets]
  );

  const place = useCallback(
    (id: string, rect: GridRect, change: RoomChange) => {
      const plan = planFor(id, rect, change);
      if (!plan) return false;
      commitWidgets(
        arrange(widgets, new Map([...plan.moved, [id, plan.rect]]))
      );
      return true;
    },
    [commitWidgets, planFor, widgets]
  );

  const updateSettings = useCallback(
    (id: string, patch: WidgetSettings) =>
      commitWidgets(
        widgets.map((w) =>
          w.id === id ? { ...w, settings: { ...w.settings, ...patch } } : w
        )
      ),
    [commitWidgets, widgets]
  );

  const removeMany = useCallback(
    (ids: readonly string[]) => {
      const gone = widgets.filter((w) => ids.includes(w.id));
      if (!gone.length) return;
      commitWidgets(widgets.filter((w) => !ids.includes(w.id)));
      say(
        gone.length === 1
          ? t("widgets_removed", { name: nameOf(gone[0].type) })
          : t("widgets_removed_many", { count: gone.length }),
        true
      );
    },
    [commitWidgets, nameOf, say, t, widgets]
  );

  const clearAll = useCallback(() => {
    if (!widgets.length) return;
    commitWidgets([]);
    say(t("widgets_cleared"), true);
  }, [commitWidgets, say, t, widgets.length]);

  const nudge = useCallback(
    (id: string, dx: number, dy: number) => {
      const widget = widgets.find((w) => w.id === id);
      if (!widget) return false;
      const col = Math.min(
        Math.max(widget.pos.col + dx, 1),
        GRID_COLUMNS - widget.size.w + 1
      );
      const row = Math.min(
        Math.max(widget.pos.row + dy, 1),
        maxRows() - widget.size.h + 1
      );
      if (col === widget.pos.col && row === widget.pos.row) return false;
      return place(
        id,
        { col, row, w: widget.size.w, h: widget.size.h },
        "move"
      );
    },
    [place, widgets]
  );

  const shiftOrder = useCallback(
    (id: string, step: number) => {
      const order = readingOrder(placed);
      const index = order.findIndex((p) => p.id === id);
      const target = index + step;
      if (index < 0 || target < 0 || target >= order.length) return;
      [order[index], order[target]] = [order[target], order[index]];
      const rects = new Map(packInOrder(order).map((p) => [p.id, p]));
      commitWidgets(
        widgets.map((w) => {
          const rect = rects.get(w.id);
          return rect ? withRect(w, rect) : w;
        })
      );
    },
    [commitWidgets, placed, widgets]
  );

  const resizeTo = useCallback(
    (id: string, [w, h]: WidgetSize) => {
      const widget = widgets.find((item) => item.id === id);
      if (!widget) return false;
      const rect = {
        col: Math.min(widget.pos.col, GRID_COLUMNS - w + 1),
        row: Math.min(widget.pos.row, maxRows() - h + 1),
        w,
        h,
      };
      if (place(id, rect, "resize")) return true;
      say(t("widgets_no_free_spot", { size: sizeLabel(w, h) }));
      return false;
    },
    [place, say, t, widgets]
  );

  const moveToFree = useCallback(
    (id: string) => {
      const widget = placed.find((p) => p.id === id);
      if (!widget) return;
      const others = placed.filter((p) => p.id !== id);
      const spot = nearestFree(others, widget, maxRows());
      if (!spot) {
        say(t("widgets_no_free_spot", { size: sizeLabel(widget.w, widget.h) }));
        return;
      }
      updateRect(id, { ...spot, w: widget.w, h: widget.h });
    },
    [placed, say, t, updateRect]
  );

  const resolve = useCallback(() => {
    const result = repairLayout(widgets);
    if (!result) {
      const largest = widgets.reduce((best, w) =>
        w.size.w * w.size.h > best.size.w * best.size.h ? w : best
      );
      say(
        t("widgets_no_free_spot", {
          size: sizeLabel(largest.size.w, largest.size.h),
        })
      );
      return null;
    }
    if (result.moved) commitWidgets(result.widgets);
    return result;
  }, [commitWidgets, say, t, widgets]);

  const fixAll = useCallback(() => {
    const resolved = resolve();
    if (resolved?.moved)
      say(t("widgets_fixed", { count: resolved.moved }), true);
  }, [resolve, say, t]);

  return {
    placed,
    nameOf,
    say,
    planFor,
    place,
    add,
    updateSettings,
    removeMany,
    clearAll,
    nudge,
    shiftOrder,
    resizeTo,
    moveToFree,
    resolve,
    fixAll,
  };
}
