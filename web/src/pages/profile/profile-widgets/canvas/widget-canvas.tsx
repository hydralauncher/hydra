import {
  useCallback,
  useEffect,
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
import {
  GRID_COLUMNS,
  firstFit,
  fits,
  overlaps,
  usedRows,
  type GridRect,
} from "../layout/grid-model";
import {
  MAX_ROWS,
  MAX_WIDGETS,
  createWidgetId,
  deriveMobileLayout,
  toPlaced,
  withRect,
  type LayoutWidget,
  type WidgetSettings,
  type WidgetType,
} from "../layout/layout-document";
import { useProfileLayout } from "../layout/use-profile-layout";
import { widgetSpec } from "../registry/widget-registry";
import { useProfileGames } from "../widgets/use-profile-games";
import { EditBar } from "../edit/edit-bar";
import { WidgetsPanel } from "../edit/widgets-panel";
import { WidgetSettingsPanel } from "../edit/widget-settings-panel";
import { ROW_GAP, ROW_HEIGHT } from "./canvas-constants";
import { useCanvasDrag, type DragInfo } from "./use-canvas-drag";
import { useNarrow } from "./use-narrow";
import { WidgetFrame } from "./widget-frame";
import "./widget-canvas.scss";
import "../widgets/widgets.scss";
import "../edit/edit-ui.scss";

type Panel = "library" | "settings" | null;

const NOTICE_MS = 3200;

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

  const finish = useCallback(async () => {
    const saved = await save();
    if (saved) onEditingChange(false);
    return saved;
  }, [onEditingChange, save]);

  useEffect(() => {
    finishRef.current = finish;
    return () => {
      finishRef.current = null;
    };
  }, [finish, finishRef]);

  const [panel, setPanel] = useState<Panel>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const gridRef = useRef<HTMLDivElement>(null);
  const noticeTimer = useRef<number | undefined>(undefined);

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

  const say = useCallback((text: string) => {
    window.clearTimeout(noticeTimer.current);
    setNotice(text);
    noticeTimer.current = window.setTimeout(() => setNotice(null), NOTICE_MS);
  }, []);

  useEffect(() => () => window.clearTimeout(noticeTimer.current), []);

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
  }, [canEdit]);

  const addWidget = useCallback(
    (type: WidgetType, at?: GridRect) => {
      const spec = widgetSpec(type);
      if (spec.singleton && widgets.some((w) => w.type === type)) return;
      if (widgets.length >= MAX_WIDGETS) {
        say(t("widgets_no_room"));
        return;
      }
      const candidates = at
        ? [
            ...spec.sizes.filter(([w, h]) => w === at.w && h === at.h),
            ...spec.sizes,
          ]
        : spec.sizes;
      let target: { rect: GridRect } | null = null;
      for (const [w, h] of candidates) {
        const spot = at ? { col: at.col, row: at.row } : firstFit(placed, w, h);
        const rect = { ...spot, w, h };
        if (rect.row + h - 1 <= MAX_ROWS && fits(placed, rect)) {
          target = { rect };
          break;
        }
      }
      if (!target) {
        say(t("widgets_no_room"));
        return;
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
        target.rect
      );
      commitWidgets([...widgets, widget]);
    },
    [commitWidgets, placed, say, t, widgets]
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
      commitWidgets(widgets.filter((w) => w.id !== id));
      setSelectedId(null);
      setPanel((current) => (current === "settings" ? "library" : current));
    },
    [commitWidgets, widgets]
  );

  const { drag, ghost, chipRef, draggedRef, startDrag } = useCanvasDrag({
    gridRef,
    enabled: canEdit,
    placed,
    onMove: updateRect,
    onResize: updateRect,
    onDrop: addWidget,
    onDragStart: (info: DragInfo) => {
      if (info.kind !== "new") setSelectedId(info.id ?? null);
    },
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
        if (event.shiftKey) layout.redo();
        else layout.undo();
      } else if (mod && key === "y") {
        event.preventDefault();
        layout.redo();
      } else if (selectedId && (key === "delete" || key === "backspace")) {
        event.preventDefault();
        removeWidget(selectedId);
      } else if (key === "escape") {
        setSelectedId(null);
        setPanel((current) => (current === "settings" ? "library" : current));
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [canEdit, layout, removeWidget, selectedId]);

  const handleSelect = useCallback(
    (widget: LayoutWidget) => {
      if (draggedRef.current) return;
      setSelectedId(widget.id);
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
  const overlapCount = Object.keys(overlaps(placed)).length;
  const ghostValid = ghost
    ? ghost.row + ghost.h - 1 <= MAX_ROWS &&
      fits(placed, ghost, drag?.kind === "new" ? undefined : drag?.id)
    : true;
  const selected = widgets.find((w) => w.id === selectedId);
  const placedTypes = useMemo(
    () => new Set(widgets.map((w) => w.type)),
    [widgets]
  );

  const gridStyle = {
    "--pw-highlight": layout.highlightColor,
    gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))`,
    gridTemplateRows: `repeat(${rows}, ${ROW_HEIGHT}px)`,
    gap: ROW_GAP,
  } as CSSProperties;

  const startMove = (event: ReactPointerEvent, widget: LayoutWidget) => {
    if ((event.target as HTMLElement).closest("button, input")) return;
    startDrag(event, { kind: "move", id: widget.id });
  };

  return (
    <div
      className={cn("widget-canvas", {
        "widget-canvas--editing": canEdit,
        "widget-canvas--narrow": narrow,
        "widget-canvas--dragging": Boolean(drag),
        "widget-canvas--resizing": drag?.kind === "resize",
      })}
      data-loaded={layout.isLoaded}
    >
      <div className="widget-canvas__grid" ref={gridRef} style={gridStyle}>
        {drag && !narrow && (
          <div className="widget-canvas__cells" style={gridStyle} aria-hidden>
            {Array.from({ length: rows * columns }, (_, index) => (
              <span key={index} className="widget-canvas__cell" />
            ))}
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
            onPointerDown={startMove}
            onResizePointerDown={(event, w) =>
              startDrag(event, { kind: "resize", id: w.id })
            }
            onSelect={handleSelect}
          />
        ))}

        {ghost && (
          <div
            className={cn("widget-canvas__ghost", {
              "widget-canvas__ghost--invalid": !ghostValid,
            })}
            style={{
              gridColumn: `${ghost.col} / span ${ghost.w}`,
              gridRow: `${ghost.row} / span ${ghost.h}`,
            }}
          >
            <span>
              {drag?.kind === "new" && drag.type
                ? `${t(`widget_${drag.type}_name`)} · `
                : ""}
              {ghost.w}×{ghost.h}
              {ghostValid ? "" : ` · ${t("widget_overlaps")}`}
            </span>
          </div>
        )}
      </div>

      {canEdit &&
        createPortal(
          <div
            className="widget-canvas__chip"
            ref={chipRef}
            hidden={drag?.kind !== "new"}
          >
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
          isLibraryOpen={panel === "library"}
          notice={notice}
          onUndo={layout.undo}
          onRedo={layout.redo}
          onHighlight={layout.commitHighlight}
          onClear={() => {
            commitWidgets([]);
            setSelectedId(null);
            setPanel((current) =>
              current === "settings" ? "library" : current
            );
          }}
          onToggleLibrary={() => {
            setSelectedId(null);
            setPanel((current) => (current === "library" ? null : "library"));
          }}
          isSaving={isSaving}
          onDone={() => void finish()}
        />
      )}

      {canEdit && panel === "library" && (
        <WidgetsPanel
          placedTypes={placedTypes}
          onAdd={(type) => addWidget(type)}
          onDragStart={(event, type) => startDrag(event, { kind: "new", type })}
          wasDragged={() => draggedRef.current}
          onClose={() => setPanel(null)}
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
          onChange={(patch) => updateSettings(selected.id, patch)}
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
