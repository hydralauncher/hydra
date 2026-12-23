import { useCallback, useMemo } from "react";
import { useTranslation } from "react-i18next";
import {
  GRID_COLUMNS,
  firstFit,
  fits,
  nearestFree,
  packInOrder,
  readingOrder,
  sizeLabel,
  type GridRect,
  type WidgetSize,
} from "../layout/grid-model";
import {
  createWidgetId,
  repairLayout,
  toPlaced,
  withRect,
  type LayoutWidget,
  type WidgetSettings,
  type WidgetType,
} from "../layout/layout-document";
import { maxRows, maxWidgets } from "../layout/layout-rules";
import { widgetSpec } from "../registry/widget-registry";

export type CellTarget = Pick<GridRect, "col" | "row">;

interface WidgetActionsOptions {
  widgets: readonly LayoutWidget[];
  commitWidgets: (widgets: readonly LayoutWidget[]) => void;
  say: (text: string, undo?: boolean) => void;
  onAdded: (id: string) => void;
}

const fitRect = (
  placed: ReturnType<typeof toPlaced>[],
  sizes: readonly WidgetSize[],
  spot: CellTarget | null
): GridRect | null => {
  if (spot) {
    const size = sizes.find(([w, h]) => fits(placed, { ...spot, w, h }));
    if (size && spot.row + size[1] - 1 <= maxRows()) {
      return { ...spot, w: size[0], h: size[1] };
    }
  }
  for (const [w, h] of sizes) {
    const free = firstFit(placed, w, h);
    if (free.row + h - 1 <= maxRows()) return { ...free, w, h };
  }
  return null;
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

  const add = useCallback(
    (type: WidgetType, at: GridRect | CellTarget | null): string | null => {
      const spec = widgetSpec(type);
      if (spec.singleton && widgets.some((w) => w.type === type)) return null;
      const rect =
        widgets.length >= maxWidgets()
          ? null
          : at && "w" in at
            ? at
            : fitRect(placed, spec.sizes, at);
      if (!rect) {
        say(t("widgets_no_room"));
        return null;
      }
      const widget = withRect(
        {
          id: createWidgetId(type),
          type,
          pos: { col: 1, row: 1 },
          size: { w: 1, h: 1 },
          settingsVersion: 1,
          settings: { ...spec.defaultSettings },
        },
        rect
      );
      commitWidgets([...widgets, widget]);
      onAdded(widget.id);
      say(t("widgets_added", { name: nameOf(type) }), true);
      return widget.id;
    },
    [commitWidgets, nameOf, onAdded, placed, say, t, widgets]
  );

  const updateRect = useCallback(
    (id: string, rect: GridRect) =>
      commitWidgets(widgets.map((w) => (w.id === id ? withRect(w, rect) : w))),
    [commitWidgets, widgets]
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
      updateRect(id, { col, row, w: widget.size.w, h: widget.size.h });
      return true;
    },
    [updateRect, widgets]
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
      if (!widget) return;
      updateRect(id, {
        col: Math.min(widget.pos.col, GRID_COLUMNS - w + 1),
        row: Math.min(widget.pos.row, maxRows() - h + 1),
        w,
        h,
      });
    },
    [updateRect, widgets]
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
    add,
    updateRect,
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
