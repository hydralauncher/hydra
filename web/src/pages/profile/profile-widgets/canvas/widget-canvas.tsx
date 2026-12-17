import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type MutableRefObject,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import { PlusIcon } from "@primer/octicons-react";
import {
  GRID_COLUMNS,
  firstFit,
  fits,
  nearestFree,
  occupied,
  overlaps,
  sizeLabel,
  usedRows,
  type GridRect,
  type WidgetSize,
} from "../layout/grid-model";
import {
  MAX_ROWS,
  MAX_WIDGETS,
  createWidgetId,
  deriveMobileLayout,
  repairLayout,
  toPlaced,
  withRect,
  type LayoutWidget,
  type WidgetSettings,
  type WidgetType,
} from "../layout/layout-document";
import { useProfileLayout } from "../layout/use-profile-layout";
import { widgetSpec } from "../registry/widget-registry";
import { WidgetMini } from "../registry/widget-mini";
import { useProfileGames } from "../widgets/use-profile-games";
import {
  HighlightContext,
  HighlightStyleContext,
} from "../widgets/highlight-context";
import { EditBar } from "../edit/edit-bar";
import { WidgetsPanel } from "../edit/widgets-panel";
import { WidgetSettingsPanel } from "../edit/widget-settings-panel";
import { ROW_GAP, ROW_HEIGHT } from "./canvas-constants";
import { playDrop } from "./drop-motion";
import { CanvasToast, type ToastState } from "./canvas-toast";
import { useCanvasDrag, type DragInfo } from "./use-canvas-drag";
import { useNarrow } from "./use-narrow";
import { WidgetFrame } from "./widget-frame";
import "./widget-canvas.scss";
import "../widgets/widgets.scss";
import "../edit/edit-ui.scss";

type Panel = "library" | "settings" | null;

const TOAST_MS = 5000;
const NEW_MS = 700;

type CellTarget = Pick<GridRect, "col" | "row">;

const ARROWS: Record<string, [number, number]> = {
  ArrowLeft: [-1, 0],
  ArrowRight: [1, 0],
  ArrowUp: [0, -1],
  ArrowDown: [0, 1],
};

interface WidgetCanvasProps {
  userId: string;
  owner: boolean;
  editing: boolean;
  onEditingChange: (editing: boolean) => void;
  onSavingChange: (isSaving: boolean) => void;
  onForbidden: () => void;
  finishRef: MutableRefObject<(() => Promise<boolean>) | null>;
}

export function WidgetCanvas({
  userId,
  owner,
  editing,
  onEditingChange,
  onSavingChange,
  onForbidden,
  finishRef,
}: Readonly<WidgetCanvasProps>) {
  const { t } = useTranslation("user_profile");
  const narrow = useNarrow();
  const games = useProfileGames();
  const fallbackGame = useMemo(() => {
    const favorite = games.find((game) => game.isFavorite);
    return favorite
      ? { shop: favorite.shop, objectId: favorite.objectId }
      : null;
  }, [games]);
  const layout = useProfileLayout(userId, editing, {
    onForbidden,
    fallbackGame,
  });
  const canEdit =
    owner && editing && !narrow && layout.isLoaded && !layout.hasLoadFailed;
  const { widgets, commitWidgets, save, isSaving } = layout;

  useEffect(() => {
    onSavingChange(isSaving);
  }, [isSaving, onSavingChange]);

  useEffect(() => () => onSavingChange(false), [onSavingChange]);

  const finishImpl = useRef<() => Promise<boolean>>(async () => false);
  const finish = useCallback(() => finishImpl.current(), []);

  useEffect(() => {
    finishRef.current = finish;
    return () => {
      finishRef.current = null;
    };
  }, [finish, finishRef]);

  const [panel, setPanel] = useState<Panel>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [toast, setToast] = useState<ToastState | null>(null);
  const [target, setTarget] = useState<CellTarget | null>(null);
  const [newId, setNewId] = useState<string | null>(null);
  const gridRef = useRef<HTMLDivElement>(null);
  const toastTimer = useRef<number | undefined>(undefined);

  const shown = useMemo(
    () =>
      layout.hasLoadFailed
        ? []
        : narrow
          ? deriveMobileLayout({
              schemaVersion: 1,
              columns: 4,
              widgets: [...widgets],
            })
          : widgets,
    [layout.hasLoadFailed, narrow, widgets]
  );
  const placed = useMemo(() => widgets.map(toPlaced), [widgets]);

  const say = useCallback((text: string, undo = false) => {
    window.clearTimeout(toastTimer.current);
    setToast({ text, undo });
    toastTimer.current = window.setTimeout(() => setToast(null), TOAST_MS);
  }, []);

  const hideToast = useCallback(() => {
    window.clearTimeout(toastTimer.current);
    setToast(null);
  }, []);

  useEffect(() => () => window.clearTimeout(toastTimer.current), []);

  useEffect(() => {
    if (!newId) return;
    const timer = window.setTimeout(() => setNewId(null), NEW_MS);
    return () => window.clearTimeout(timer);
  }, [newId]);

  useEffect(() => {
    if (!canEdit) return;
    document.body.style.setProperty("--pw-highlight", layout.highlightColor);
    return () => {
      document.body.style.removeProperty("--pw-highlight");
    };
  }, [canEdit, layout.highlightColor]);

  useEffect(() => {
    if (canEdit) return;
    setPanel(null);
    setSelectedId(null);
    setTarget(null);
  }, [canEdit]);

  const addWidget = useCallback(
    (type: WidgetType, at?: GridRect | CellTarget | null): string | null => {
      const spec = widgetSpec(type);
      const name = t(`widget_${type}_name`);
      if (spec.singleton && widgets.some((w) => w.type === type)) return null;
      if (widgets.length >= MAX_WIDGETS) {
        say(t("widgets_no_room"));
        return null;
      }
      let rect: GridRect | null = null;
      if (at && "w" in at) {
        rect = at;
      } else {
        const spot = at ?? target;
        if (spot) {
          const size = spec.sizes.find(([w, h]) =>
            fits(placed, { ...spot, w, h })
          );
          if (size && spot.row + size[1] - 1 <= MAX_ROWS) {
            rect = { ...spot, w: size[0], h: size[1] };
          }
        }
        for (const [w, h] of rect ? [] : spec.sizes) {
          const spotFree = firstFit(placed, w, h);
          if (spotFree.row + h - 1 <= MAX_ROWS) {
            rect = { ...spotFree, w, h };
            break;
          }
        }
      }
      if (!rect) {
        say(t("widgets_no_room"));
        return null;
      }
      const widget: LayoutWidget = withRect(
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
      setSelectedId(widget.id);
      setTarget(null);
      setNewId(widget.id);
      say(t("widgets_added", { name }), true);
      return widget.id;
    },
    [commitWidgets, placed, say, t, target, widgets]
  );

  const updateRect = useCallback(
    (id: string, rect: GridRect) => {
      commitWidgets(widgets.map((w) => (w.id === id ? withRect(w, rect) : w)));
    },
    [commitWidgets, widgets]
  );

  const updateSettings = useCallback(
    (id: string, patch: WidgetSettings) => {
      commitWidgets(
        widgets.map((w) =>
          w.id === id ? { ...w, settings: { ...w.settings, ...patch } } : w
        )
      );
    },
    [commitWidgets, widgets]
  );

  const removeWidget = useCallback(
    (id: string) => {
      const widget = widgets.find((w) => w.id === id);
      if (!widget) return;
      commitWidgets(widgets.filter((w) => w.id !== id));
      setSelectedId((current) => (current === id ? null : current));
      if (selectedId === id) {
        setPanel((current) => (current === "settings" ? "library" : current));
      }
      say(
        t("widgets_removed", { name: t(`widget_${widget.type}_name`) }),
        true
      );
    },
    [commitWidgets, say, selectedId, t, widgets]
  );

  const nudge = useCallback(
    (id: string, dx: number, dy: number) => {
      const widget = widgets.find((w) => w.id === id);
      if (!widget) return;
      const col = Math.min(
        Math.max(widget.pos.col + dx, 1),
        GRID_COLUMNS - widget.size.w + 1
      );
      const row = Math.min(
        Math.max(widget.pos.row + dy, 1),
        MAX_ROWS - widget.size.h + 1
      );
      if (col === widget.pos.col && row === widget.pos.row) return;
      updateRect(id, { col, row, w: widget.size.w, h: widget.size.h });
      gridRef.current
        ?.querySelector(`[data-wid="${CSS.escape(id)}"]`)
        ?.scrollIntoView({ block: "nearest", behavior: "smooth" });
    },
    [updateRect, widgets]
  );

  const resizeTo = useCallback(
    (id: string, size: WidgetSize) => {
      const widget = widgets.find((w) => w.id === id);
      if (!widget) return;
      updateRect(id, {
        col: Math.min(widget.pos.col, GRID_COLUMNS - size[0] + 1),
        row: Math.min(widget.pos.row, MAX_ROWS - size[1] + 1),
        w: size[0],
        h: size[1],
      });
    },
    [updateRect, widgets]
  );

  const moveToFree = useCallback(
    (id: string) => {
      const widget = placed.find((p) => p.id === id);
      if (!widget) return;
      const spot = nearestFree(
        placed.filter((p) => p.id !== id),
        widget,
        MAX_ROWS
      );
      if (!spot) {
        say(t("widgets_fix_no_room"));
        return;
      }
      updateRect(id, { ...spot, w: widget.w, h: widget.h });
    },
    [placed, say, t, updateRect]
  );

  const applyResolved = useCallback(() => {
    const result = repairLayout(widgets);
    if (!result) {
      say(t("widgets_fix_no_room"));
      return null;
    }
    if (result.moved) commitWidgets(result.widgets);
    return result;
  }, [commitWidgets, say, t, widgets]);

  const fixAll = useCallback(() => {
    const resolved = applyResolved();
    if (!resolved?.moved) return;
    say(t("widgets_fixed", { count: resolved.moved }), true);
  }, [applyResolved, say, t]);

  finishImpl.current = async () => {
    const resolved = applyResolved();
    if (!resolved) return false;
    const saved = await save(resolved.widgets);
    if (!saved) return false;
    setPanel(null);
    setSelectedId(null);
    setTarget(null);
    if (resolved.moved)
      say(t("widgets_saved_moved", { count: resolved.moved }));
    else hideToast();
    onEditingChange(false);
    return true;
  };

  const { drag, ghost, chipRef, draggedRef, startDrag, consumeFlip } =
    useCanvasDrag({
      gridRef,
      enabled: canEdit,
      placed,
      onMove: updateRect,
      onResize: updateRect,
      onDrop: addWidget,
      onDragStart: (info: DragInfo) => {
        setNewId(null);
        setSelectedId(info.kind === "new" ? null : (info.id ?? null));
      },
    });

  useLayoutEffect(() => {
    if (drag) return;
    const flip = consumeFlip();
    if (flip && gridRef.current) playDrop(gridRef.current, flip);
  });

  useEffect(() => {
    if (!canEdit) return;
    const onKey = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      if (target && ["INPUT", "TEXTAREA"].includes(target.tagName)) return;
      const mod = event.ctrlKey || event.metaKey;
      const key = event.key.toLowerCase();
      if (mod && key === "z") {
        event.preventDefault();
        hideToast();
        if (event.shiftKey) layout.redo();
        else layout.undo();
        return;
      }
      if (mod && key === "y") {
        event.preventDefault();
        hideToast();
        layout.redo();
        return;
      }
      if (!selectedId) return;
      const arrow = ARROWS[event.key];
      if (arrow) {
        event.preventDefault();
        nudge(selectedId, arrow[0], arrow[1]);
      } else if (key === "delete" || key === "backspace") {
        event.preventDefault();
        removeWidget(selectedId);
      } else if (event.key === "Escape") {
        setSelectedId(null);
        setPanel((current) => (current === "settings" ? "library" : current));
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [canEdit, hideToast, layout, nudge, removeWidget, selectedId]);

  const handleSelect = useCallback(
    (widget: LayoutWidget) => {
      if (draggedRef.current) return;
      setSelectedId(widget.id);
      setTarget(null);
      setPanel("settings");
    },
    [draggedRef]
  );

  const rows = narrow
    ? Math.max(
        1,
        shown.reduce((sum, w) => sum + w.size.h, 0)
      )
    : Math.max(
        1,
        canEdit
          ? Math.min(MAX_ROWS, Math.max(usedRows(placed) + 2, 4))
          : usedRows(placed)
      );
  const columns = narrow ? 1 : GRID_COLUMNS;
  const used = usedRows(placed);
  const bad = canEdit ? overlaps(placed) : {};
  const overlapCount = Object.keys(bad).length;
  const dragWidget =
    drag && drag.kind !== "new"
      ? placed.find((p) => p.id === drag.id)
      : undefined;
  const ghostValid = ghost
    ? ghost.row + ghost.h - 1 <= MAX_ROWS &&
      fits(placed, ghost, drag?.kind === "new" ? undefined : drag?.id)
    : true;
  const selected = widgets.find((w) => w.id === selectedId);
  const placedTypes = useMemo(
    () => new Set(widgets.map((w) => w.type)),
    [widgets]
  );

  const cells: CellTarget[] = [];
  if (canEdit) {
    const taken = occupied(placed);
    for (let row = 1; row <= rows; row++) {
      for (let col = 1; col <= GRID_COLUMNS; col++) {
        if (!taken.has(`${col},${row}`)) cells.push({ col, row });
      }
    }
  }

  let footprintLabel = "";
  if (ghost && !(dragWidget && drag?.kind === "resize")) {
    const size = sizeLabel(ghost.w, ghost.h);
    const head = ghostValid ? "" : `${t("widget_overlaps")} · `;
    footprintLabel = dragWidget
      ? `${head}${size}`
      : `${head}${drag?.type ? t(`widget_${drag.type}_name`) : ""} · ${size}`;
  }

  const gridStyle = {
    "--pw-highlight": layout.highlightColor,
    gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))`,
    gridTemplateRows: `repeat(${rows}, ${ROW_HEIGHT}px)`,
    gap: ROW_GAP,
  } as CSSProperties;

  const startMove = (event: ReactPointerEvent, widget: LayoutWidget) => {
    if (
      (event.target as HTMLElement).closest(
        "button, input, .widget-frame__resize"
      )
    ) {
      return;
    }
    startDrag(event, { kind: "move", id: widget.id });
  };

  const pickCell = (cell: CellTarget) => {
    setPanel("library");
    setTarget(cell);
    setSelectedId(null);
  };

  return (
    <div
      className={cn("widget-canvas", {
        "widget-canvas--editing": canEdit,
        "widget-canvas--narrow": narrow,
        "widget-canvas--dragging": Boolean(drag) && drag?.kind !== "resize",
        "widget-canvas--resizing": drag?.kind === "resize",
      })}
      data-loaded={layout.isLoaded}
    >
      <HighlightContext.Provider value={layout.highlightColor}>
        <HighlightStyleContext.Provider value={layout.highlightStyle}>
          <div className="widget-canvas__grid" ref={gridRef} style={gridStyle}>
            {cells.map((cell) => {
              const isTarget =
                panel === "library" &&
                target?.col === cell.col &&
                target?.row === cell.row;
              return (
                <button
                  key={`${cell.col},${cell.row}`}
                  type="button"
                  className={cn("widget-canvas__cell", {
                    "widget-canvas__cell--target": isTarget,
                  })}
                  style={{ gridColumn: cell.col, gridRow: cell.row }}
                  onClick={() => pickCell(cell)}
                  aria-label={t("widgets_cell_aria", cell)}
                  title={t("widgets_cell_title")}
                >
                  <PlusIcon size={16} />
                  <span>
                    {isTarget
                      ? t("widgets_cell_target")
                      : t("widgets_cell_add")}
                  </span>
                </button>
              );
            })}

            {ghost && (
              <div
                className={cn("widget-canvas__footprint", {
                  "widget-canvas__footprint--move": Boolean(dragWidget),
                  "widget-canvas__footprint--bad": !ghostValid,
                })}
                style={{
                  gridColumn: `${ghost.col} / span ${ghost.w}`,
                  gridRow: `${ghost.row} / span ${ghost.h}`,
                }}
              >
                {footprintLabel}
              </div>
            )}

            {shown.map((widget) => (
              <WidgetFrame
                key={widget.id}
                widget={widget}
                isEditing={canEdit}
                isSelected={canEdit && widget.id === selectedId}
                isDragging={drag?.kind === "move" && drag.id === widget.id}
                isResizing={drag?.kind === "resize" && drag.id === widget.id}
                isBad={Boolean(bad[widget.id])}
                isNew={widget.id === newId}
                ghost={drag?.id === widget.id ? ghost : null}
                onPointerDown={startMove}
                onResizePointerDown={(event, w) =>
                  startDrag(event, { kind: "resize", id: w.id })
                }
                onSelect={handleSelect}
                onRemove={(w) => removeWidget(w.id)}
              />
            ))}
          </div>
        </HighlightStyleContext.Provider>
      </HighlightContext.Provider>

      {canEdit &&
        createPortal(
          <div
            className="widget-canvas__chip"
            ref={chipRef}
            hidden={drag?.kind !== "new"}
          >
            {drag?.type && (
              <WidgetMini
                type={drag.type}
                className="widget-canvas__chip-mini"
              />
            )}
            {drag?.type ? t(`widget_${drag.type}_name`) : ""}
          </div>,
          document.body
        )}

      {canEdit && (
        <EditBar
          canUndo={layout.canUndo}
          canRedo={layout.canRedo}
          usedRows={used}
          overlapCount={overlapCount}
          highlightColor={layout.highlightColor}
          highlightStyle={layout.highlightStyle}
          isLibraryOpen={panel === "library"}
          onUndo={() => {
            hideToast();
            layout.undo();
          }}
          onRedo={() => {
            hideToast();
            layout.redo();
          }}
          onFix={fixAll}
          onHighlight={layout.commitHighlight}
          onHighlightStyle={layout.commitHighlightStyle}
          onToggleLibrary={() => {
            setSelectedId(null);
            setTarget(null);
            setPanel((current) => (current === "library" ? null : "library"));
          }}
          isSaving={isSaving}
          onDone={() => void finish()}
        />
      )}

      {toast && (
        <CanvasToast
          toast={toast}
          canUndo={toast.undo && layout.canUndo}
          onUndo={() => {
            hideToast();
            layout.undo();
          }}
        />
      )}

      {canEdit && panel === "library" && (
        <WidgetsPanel
          placedTypes={placedTypes}
          target={target}
          onClearTarget={() => setTarget(null)}
          onAdd={(type) => addWidget(type)}
          onDragStart={(event, type) => startDrag(event, { kind: "new", type })}
          wasDragged={() => draggedRef.current}
          onClose={() => {
            setTarget(null);
            setPanel(null);
          }}
        />
      )}

      {canEdit && panel === "settings" && selected && (
        <WidgetSettingsPanel
          key={selected.id}
          widget={selected}
          onBack={() => {
            setSelectedId(null);
            setPanel("library");
          }}
          overlapsWith={[...(bad[selected.id] ?? [])].map((id) => {
            const other = widgets.find((w) => w.id === id);
            return other ? t(`widget_${other.type}_name`) : id;
          })}
          onChange={(patch) => updateSettings(selected.id, patch)}
          onResize={(size) => resizeTo(selected.id, size)}
          onNudge={(dx, dy) => nudge(selected.id, dx, dy)}
          onMoveToFree={() => moveToFree(selected.id)}
          onRemove={() => removeWidget(selected.id)}
          onDone={() => {
            setSelectedId(null);
            setPanel(null);
          }}
        />
      )}
    </div>
  );
}
