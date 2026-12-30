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
import {
  GRID_COLUMNS,
  offeredRows,
  sizeLabel,
  usedRows,
  type GridRect,
  type WidgetSize,
} from "../layout/grid-model";
import {
  deriveMobileLayout,
  toPlaced,
  type LayoutWidget,
  type WidgetType,
} from "../layout/layout-document";
import { maxRows } from "../layout/layout-rules";
import type { RoomChange } from "../layout/make-room";
import { useProfileLayout } from "../layout/use-profile-layout";
import { WidgetMini } from "../registry/widget-mini";
import { HighlightContext } from "../widgets/highlight-context";
import {
  OverviewSeedContext,
  createOverviewSeed,
} from "../widgets/overview-seed";
import type { EditBarPopover } from "../edit/edit-bar";
import { EditBarSave } from "../edit/edit-bar-save";
import { slideBarOut } from "../edit/slide-bar-out";
import {
  NARROW_ROW_GAP,
  NARROW_ROW_HEIGHT,
  ROW_GAP,
  ROW_HEIGHT,
} from "./canvas-constants";
import { CanvasCells } from "./canvas-cells";
import { CanvasEditor } from "./canvas-editor";
import type { DotField } from "./dot-field";
import { DotGrid } from "./dot-grid";
import { endSwell, playSettle, playSwell } from "./edit-wave";
import { EditLayer } from "./edit-layer";
import type { LandingSound } from "./edit-sounds";
import { preloadEditSounds } from "./edit-sound-player";
import { LayoutLoadError } from "./layout-load-error";
import { CanvasToast } from "./canvas-toast";
import {
  playDrop,
  playResize,
  prefersReducedMotion,
  rectOf,
  type PendingFlip,
} from "./drop-motion";
import { useArrivals } from "./use-arrivals";
import { useCanvasDrag, type DragInfo, type DragKind } from "./use-canvas-drag";
import { useCanvasKeys } from "./use-canvas-keys";
import { useCanvasToast } from "./use-canvas-toast";
import { scrollToWidget } from "./page-scroll";
import { useLeavingWidgets } from "./use-leaving-widgets";
import { useMarquee } from "./use-marquee";
import { hoverLight } from "./hover-light";
import { useNarrow } from "./use-narrow";
import {
  OPEN_AFTER_DROP_MS,
  OPEN_AFTER_LANDING_MS,
  useOpenSettings,
} from "./use-open-settings";
import { trayContent, useSelection, type TrayContent } from "./use-selection";
import { useTrayPlacement, type TrayBox } from "./use-tray-placement";
import { useSettled } from "./use-settled";
import { useTitleOffset } from "./use-title-offset";
import {
  arrange,
  useWidgetActions,
  type CellTarget,
} from "./use-widget-actions";
import { useWidgetShift } from "./use-widget-shift";
import { takeThumb } from "./widget-flight";
import { WidgetFrame } from "./widget-frame";
import { EditProfileMedia } from "../../edit-profile-modal/edit-profile-media";
import { LeaveEditGuard } from "../../profile-edit/leave-edit-guard";
import { useProfileDraft } from "../../profile-edit/profile-draft";
import { EditTray } from "../edit/edit-tray";
import { useWidgetTour } from "../tour/use-widget-tour";
import { WidgetTour } from "../tour/widget-tour";
import { hideTip } from "../tooltip/cursor-tip-store";
import { TipEnabledContext } from "../tooltip/use-tip";
import "./widget-canvas.scss";

const CHANGE_OF: Record<DragKind, RoomChange> = {
  move: "move",
  resize: "resize",
  new: "add",
};

const NEW_MS = 700;
const MAKE_ROOM_MS = 120;
const CLICK_BLOCK_MS = 80;

const TOAST_BOTTOM = 64;

const TOAST_MARGIN = 12;

const besideBox = (width: number, box: TrayBox): CSSProperties | undefined => {
  if (box.y > TOAST_BOTTOM) return undefined;
  const after = width - box.x - box.w;
  const free = Math.max(box.x, after);
  return {
    left: box.x >= after ? free / 2 : width - free / 2,
    maxWidth: free - TOAST_MARGIN * 2,
  };
};

const trayTarget = (
  content: TrayContent | null,
  target: CellTarget | null
): { content: string | null; keep: GridRect | null } => {
  if (!content?.variant) return { content: null, keep: null };
  const { variant, chosen } = content;
  if (variant === "settings") {
    return { content: chosen[0].id, keep: toPlaced(chosen[0]) };
  }
  const keep =
    variant === "library" && target ? { ...target, w: 1, h: 1 } : null;
  return { content: variant, keep };
};

interface WidgetCanvasProps {
  userId: string;
  owner: boolean;
  editing: boolean;
  onEditingChange: (editing: boolean) => void;
  isSavingProfile: boolean;
  onSave: () => void;
  onCancel: () => void;
  onForbidden: () => void;
  onHighlightChange: (highlightColor: string) => void;
  finishRef: MutableRefObject<(() => Promise<boolean>) | null>;
}

export function WidgetCanvas({
  userId,
  owner,
  editing,
  onEditingChange,
  isSavingProfile,
  onSave,
  onCancel,
  onForbidden,
  onHighlightChange,
  finishRef,
}: Readonly<WidgetCanvasProps>) {
  const { t } = useTranslation("user_profile");
  const narrow = useNarrow();
  const { toast, say, sayProblem, hide: hideToast } = useCanvasToast();
  const layout = useProfileLayout(userId, editing, {
    owner,
    onForbidden,
    onProblem: sayProblem,
  });
  const canEdit = owner && editing && layout.isLoaded && !layout.hasLoadFailed;
  const canArrange = canEdit && !narrow;
  const { widgets, commitWidgets, save, isSaving, overview, seedWidgets } =
    layout;
  const seed = useMemo(
    () =>
      createOverviewSeed(overview, seedWidgets ?? [], owner ? userId : null),
    [overview, seedWidgets, owner, userId]
  );
  const selection = useSelection();
  const {
    openMedia,
    setOpenMedia,
    isDirty: isProfileDirty,
  } = useProfileDraft();

  useEffect(() => {
    if (!editing) return;
    hideTip();
    hideToast();
  }, [editing, hideToast]);

  const { isLoaded, hasLoadFailed, highlightColor } = layout;
  useEffect(() => {
    if (isLoaded && !hasLoadFailed) onHighlightChange(highlightColor);
  }, [isLoaded, hasLoadFailed, highlightColor, onHighlightChange]);
  const light = useMemo(
    () => (isLoaded && !canEdit ? hoverLight(highlightColor) : undefined),
    [isLoaded, canEdit, highlightColor]
  );
  const [target, setTarget] = useState<CellTarget | null>(null);
  const [newId, setNewId] = useState<string | null>(null);
  const [popover, setPopover] = useState<EditBarPopover>(null);
  const gridRef = useRef<HTMLDivElement>(null);
  const layerRef = useRef<HTMLDivElement>(null);
  const mediaTrayRef = useRef<HTMLDivElement>(null);
  const fieldRef = useRef<DotField | null>(null);
  const clickBlocked = useRef(false);

  const { select, toggle, setIds } = selection;
  const handleAdded = useCallback(
    (id: string) => {
      setIds([id]);
      setTarget(null);
    },
    [setIds]
  );

  const actions = useWidgetActions({
    widgets,
    commitWidgets,
    say,
    onAdded: handleAdded,
  });
  const { placed } = actions;

  const finishImpl = useRef<() => Promise<boolean>>(async () => false);
  const finish = useCallback(() => finishImpl.current(), []);

  useEffect(() => {
    finishRef.current = finish;
    return () => {
      finishRef.current = null;
    };
  }, [finish, finishRef]);

  useEffect(() => {
    if (!newId) return;
    const timer = window.setTimeout(() => setNewId(null), NEW_MS);
    return () => window.clearTimeout(timer);
  }, [newId]);

  const { ids: selectedIds, deselect } = selection;
  const isSelectionGone =
    selectedIds.length > 0 &&
    !widgets.some((widget) => selectedIds.includes(widget.id));
  useEffect(() => {
    if (isSelectionGone) deselect();
  }, [isSelectionGone, deselect]);

  const { reset: resetSelection } = selection;
  useEffect(() => {
    resetSelection();
    setTarget(null);
    setPopover(null);
  }, [canEdit, narrow, resetSelection]);

  const { panel: openPanel } = selection;
  useEffect(() => {
    if (openPanel || selectedIds.length) setOpenMedia(null);
  }, [openPanel, selectedIds, setOpenMedia]);

  useEffect(() => {
    if (!openMedia) return;
    resetSelection();
    setTarget(null);
    setPopover(null);
    if (!narrow) return;
    document
      .querySelector(".profile-showcase-hero")
      ?.scrollIntoView({ block: "start", behavior: "smooth" });
  }, [openMedia, narrow, resetSelection]);

  const { tour, ...tourActions } = useWidgetTour({
    isReady: canEdit,
    narrow,
    widgets,
    onStart: () => {
      openSettings.cancel();
      arrivals.cancelAll();
      resetSelection();
      setTarget(null);
      setPopover(null);
      setOpenMedia(null);
    },
  });

  finishImpl.current = async () => {
    openSettings.cancel();
    arrivals.cancelAll();
    if (hasLoadFailed) {
      onEditingChange(false);
      return true;
    }
    const resolved = actions.resolve();
    if (!resolved) return false;
    const saved = await save(resolved.widgets);
    if (!saved) return false;
    resetSelection();
    setTarget(null);
    if (resolved.moved)
      say(t("widgets_saved_moved", { count: resolved.moved }), true);
    else hideToast();
    slideBarOut(layerRef.current);
    onEditingChange(false);
    return true;
  };

  const handledShift = useRef<string | null>(null);
  const landingSound = useRef<LandingSound>("drop");
  const pendingResize = useRef<PendingFlip | null>(null);
  const { drag, ghost, refused, chipRef, draggedRef, startDrag, consumeFlip } =
    useCanvasDrag({
      gridRef,
      enabled: canArrange,
      placed,
      canResize: (id, rect) => actions.planFor(id, rect, "resize") !== null,
      onSnap: (id) => {
        pendingResize.current = {
          id,
          from: gridRef.current ? rectOf(gridRef.current, id) : null,
        };
      },
      onMove: (id, rect) => {
        if (actions.place(id, rect, "move")) handledShift.current = id;
        else landingSound.current = "deny";
      },
      onResize: (id, rect) => {
        landingSound.current = "resize";
        if (actions.place(id, rect, "resize")) handledShift.current = id;
      },
      onDrop: (type, rect) => {
        const id = actions.add(type, rect);
        landingSound.current = "add";
        if (id) {
          setNewId(id);
          openSettings.expect(id);
          openSettings.openAfter(id, OPEN_AFTER_DROP_MS);
        }
        return id;
      },
      onDragStart: (info: DragInfo) => {
        openSettings.cancel();
        arrivals.makeWay(info.id);
        setNewId(null);
        landingSound.current = info.kind === "resize" ? "resize" : "drop";
        if (info.kind === "new" || !info.id) return;
        if (gridRef.current) endSwell(gridRef.current, info.id);
        if (!selection.ids.includes(info.id)) selection.setIds([info.id]);
      },
    });

  const openSettings = useOpenSettings({
    isReady: canEdit,
    isBlocked: isSaving || Boolean(drag) || popover !== null || tour !== null,
    narrow,
    widgets,
    selection,
  });

  const content: TrayContent = openMedia
    ? { variant: openMedia, chosen: [] }
    : trayContent(selection, widgets);
  const isTrayOpen = canEdit && content.variant !== null;
  const pendingNudge = useRef<string | null>(null);
  const scrollAhead = useRef(0);
  useLayoutEffect(() => {
    const id = pendingNudge.current;
    pendingNudge.current = null;
    scrollAhead.current =
      id && gridRef.current && layerRef.current
        ? scrollToWidget(gridRef.current, layerRef.current, id)
        : 0;
  });

  const tray = useTrayPlacement({
    gridRef,
    layerRef,
    scrollAhead,
    placed,
    isDragging: Boolean(drag),
    isMedia: openMedia !== null,
    ...trayTarget(canArrange ? content : null, target),
  });

  useLayoutEffect(() => {
    if (drag) return;
    const flip = consumeFlip();
    if (flip && gridRef.current) {
      playDrop(gridRef.current, { ...flip, landing: landingSound.current });
    }
  });

  const { openAfter } = openSettings;
  const handleArrived = useCallback(
    (id: string) => openAfter(id, OPEN_AFTER_LANDING_MS),
    [openAfter]
  );
  const arrivals = useArrivals({
    gridRef,
    layerRef,
    isReady: canEdit,
    narrow,
    widgets,
    keepOff: tray.keepOff,
    onArrived: handleArrived,
  });
  const { list, leavingIds } = useLeavingWidgets({
    gridRef,
    fieldRef,
    enabled: canArrange,
    widgets,
    onLeave: arrivals.makeWay,
  });

  const addFromList = (type: WidgetType, source: HTMLElement | null) => {
    const thumb = takeThumb(source, actions.nameOf(type));
    const id = actions.add(type, target);
    if (!id) return;
    if (prefersReducedMotion()) setNewId(id);
    openSettings.expect(id);
    arrivals.expect(id, thumb);
  };

  useTitleOffset({
    gridRef,
    enabled: canEdit,
    narrow,
    widgets,
    highlightColor,
  });

  useLayoutEffect(() => {
    const grid = gridRef.current;
    if (!canEdit || !grid) return;
    playSwell(grid);
    return () => playSettle(grid);
  }, [canEdit]);

  useEffect(() => {
    if (canArrange) preloadEditSounds();
  }, [canArrange]);

  const { resizeTo } = actions;
  const editorActions = {
    ...actions,
    resizeTo: (id: string, size: WidgetSize) => {
      const from = gridRef.current ? rectOf(gridRef.current, id) : null;
      if (!resizeTo(id, size)) return false;
      pendingResize.current = { id, from };
      handledShift.current = id;
      return true;
    },
  };

  useCanvasKeys({
    enabled: canArrange && !tour,
    selectedIds: selection.ids,
    onUndo: () => {
      hideToast();
      layout.undo();
    },
    onRedo: () => {
      hideToast();
      layout.redo();
    },
    onNudge: (id, dx, dy) => {
      if (actions.nudge(id, dx, dy)) {
        pendingNudge.current = id;
        return;
      }
      const widget = placed.find((p) => p.id === id);
      if (!widget || !gridRef.current || !layerRef.current) return;
      tray.keepOff(
        widget,
        scrollToWidget(gridRef.current, layerRef.current, id)
      );
    },
    onRemove: (ids) => {
      actions.removeMany(ids);
      selection.deselect();
    },
    onEscape: () => {
      setPopover(null);
      setOpenMedia(null);
      if (selection.ids.length) selection.deselect();
    },
  });

  const blockClick = useCallback(() => {
    clickBlocked.current = true;
    window.setTimeout(() => {
      clickBlocked.current = false;
    }, CLICK_BLOCK_MS);
  }, []);

  const marquee = useMarquee(
    gridRef,
    canArrange,
    (ids, additive) => {
      setTarget(null);
      selection.setMany(additive ? [...selection.ids, ...ids] : ids);
    },
    blockClick
  );

  const startMove = useCallback(
    (event: ReactPointerEvent, widget: LayoutWidget) => {
      if (
        (event.target as HTMLElement).closest(
          "button, input, .widget-frame__resize"
        )
      ) {
        return;
      }
      startDrag(event, { kind: "move", id: widget.id });
    },
    [startDrag]
  );

  const startResize = useCallback(
    (event: ReactPointerEvent, widget: LayoutWidget) =>
      startDrag(event, { kind: "resize", id: widget.id }),
    [startDrag]
  );

  const latestRef = useRef({ actions, selection });
  latestRef.current = { actions, selection };

  const handleEdit = useCallback(
    (widget: LayoutWidget) => {
      setTarget(null);
      select(widget.id);
    },
    [select]
  );

  const handleRemove = useCallback((widget: LayoutWidget) => {
    const { actions: current, selection: chosen } = latestRef.current;
    current.removeMany([widget.id]);
    if (chosen.ids.includes(widget.id)) chosen.deselect();
  }, []);

  const handleSelect = useCallback(
    (widget: LayoutWidget, additive: boolean) => {
      if (draggedRef.current || clickBlocked.current) return;
      setTarget(null);
      if (additive && !narrow) toggle(widget.id);
      else select(widget.id);
    },
    [draggedRef, narrow, select, toggle]
  );

  const { planFor } = actions;
  const planAt = useCallback(
    (rect: GridRect | null) =>
      drag && rect
        ? planFor(drag.id ?? null, rect, CHANGE_OF[drag.kind])
        : null,
    [drag, planFor]
  );
  const settledGhost = useSettled(ghost, MAKE_ROOM_MS);
  const plan = useMemo(() => planAt(ghost), [planAt, ghost]);
  const isResizing = drag?.kind === "resize";
  const preview = useMemo(
    () => (isResizing ? plan : planAt(settledGhost)),
    [isResizing, plan, planAt, settledGhost]
  );

  const shown = useMemo(
    () =>
      !layout.isLoaded || layout.hasLoadFailed
        ? []
        : narrow
          ? deriveMobileLayout({
              schemaVersion: 1,
              columns: 4,
              widgets: [...widgets],
            })
          : widgets,
    [layout.isLoaded, layout.hasLoadFailed, narrow, widgets]
  );

  const savedWidths = useMemo(
    () => new Map(widgets.map(({ id, size }) => [id, size.w])),
    [widgets]
  );

  const used = usedRows(placed);
  const rows = narrow
    ? Math.max(
        1,
        shown.reduce((sum, w) => sum + w.size.h, 0)
      )
    : Math.max(1, canEdit ? offeredRows(placed, maxRows()) : used);
  const dragWidget =
    drag && drag.kind !== "new"
      ? placed.find((p) => p.id === drag.id)
      : undefined;
  const ghostValid = plan !== null || ghost !== settledGhost || !ghost;
  const landing = isResizing ? null : (plan?.rect ?? ghost);

  const tourStep = tour?.steps[tour.index];
  const tourWidgetId =
    tour && tourStep !== "color" && tourStep !== "add" ? tour.widgetId : null;

  const arranged = useMemo(
    () =>
      preview
        ? arrange(
            list,
            isResizing && drag?.id
              ? new Map([...preview.moved, [drag.id, preview.rect]])
              : preview.moved
          )
        : list,
    [list, preview, isResizing, drag]
  );
  const frames = canArrange ? arranged : shown;

  useLayoutEffect(() => {
    const resize = pendingResize.current;
    pendingResize.current = null;
    if (resize && gridRef.current) playResize(gridRef.current, resize);
  }, [widgets, frames]);

  useWidgetShift({
    gridRef,
    enabled: canArrange,
    widgets: frames,
    handledRef: handledShift,
  });
  const isBare = canEdit && frames.length === 0;

  let footprintLabel = "";
  if (ghost && !isResizing) {
    const size = sizeLabel(ghost.w, ghost.h);
    const head = ghostValid ? "" : `${t("widget_no_space")} · `;
    footprintLabel = dragWidget
      ? `${head}${size}`
      : `${head}${drag?.type ? t(`widget_${drag.type}_name`) : ""} · ${size}`;
  }

  const gridStyle = {
    "--pw-highlight": highlightColor,
    "--pw-light": light,
    gridTemplateColumns: `repeat(${narrow ? 1 : GRID_COLUMNS}, minmax(0, 1fr))`,
    gridTemplateRows: `repeat(${rows}, ${narrow ? NARROW_ROW_HEIGHT : ROW_HEIGHT}px)`,
    gridAutoRows: ROW_HEIGHT,
    gap: narrow ? NARROW_ROW_GAP : ROW_GAP,
  } as CSSProperties;

  const toastStyle =
    isTrayOpen && tray.box && layerRef.current
      ? besideBox(layerRef.current.clientWidth, tray.box)
      : undefined;

  const undoFromToast = () => {
    hideToast();
    layout.undo();
    if (!editing) onEditingChange(true);
  };

  const cancelEditing = () => {
    openSettings.cancel();
    arrivals.cancelAll();
    layout.discard();
    hideToast();
    slideBarOut(layerRef.current);
    onCancel();
  };

  const leaveGuard = (
    <LeaveEditGuard
      isActive={owner && editing && (isProfileDirty || layout.isDirty)}
      onLeave={cancelEditing}
    />
  );

  if (layout.hasLoadFailed) {
    return (
      <div className="widget-canvas">
        <LayoutLoadError onRetry={layout.retry} />
        {leaveGuard}
        {owner && editing && (
          <EditLayer ref={layerRef}>
            {openMedia && (
              <EditTray
                ref={mediaTrayRef}
                label={t(`edit_profile_tab_${openMedia}`)}
                variant={openMedia}
                box={null}
              >
                <EditProfileMedia key={openMedia} kind={openMedia} />
              </EditTray>
            )}
            <div className="edit-layer__dock">
              <div className="edit-bar">
                <EditBarSave
                  isSaving={isSavingProfile}
                  isShownSaving={isSavingProfile}
                  onCancel={onCancel}
                  onSave={onSave}
                />
              </div>
            </div>
          </EditLayer>
        )}
      </div>
    );
  }

  return (
    <div
      className={cn("widget-canvas", {
        "widget-canvas--editing": canEdit,
        "widget-canvas--tray": isTrayOpen,
        "widget-canvas--narrow": narrow,
        "widget-canvas--bare": isBare,
        "widget-canvas--dragging": Boolean(drag) && !isResizing,
        "widget-canvas--resizing": isResizing,
      })}
      data-loaded={layout.isLoaded}
    >
      {leaveGuard}
      {canArrange && <DotGrid fieldRef={fieldRef} />}
      <TipEnabledContext.Provider value={!editing}>
        <HighlightContext.Provider value={layout.highlightColor}>
          <OverviewSeedContext.Provider value={seed}>
            <div
              className="widget-canvas__grid"
              ref={gridRef}
              style={gridStyle}
              onPointerDown={marquee.start}
            >
              {canArrange && (
                <CanvasCells
                  placed={
                    leavingIds.size || preview?.moved.size || isResizing
                      ? arranged.map(toPlaced)
                      : placed
                  }
                  rows={rows}
                  target={selection.panel === "library" ? target : null}
                  onPick={(cell) => {
                    if (clickBlocked.current) return;
                    setTarget(cell);
                    setPopover(null);
                    selection.setIds([]);
                    selection.setPanel("library");
                  }}
                />
              )}

              {landing && (
                <div
                  className={cn("widget-canvas__footprint", {
                    "widget-canvas__footprint--move": Boolean(dragWidget),
                    "widget-canvas__footprint--bad": !ghostValid,
                  })}
                  style={{
                    gridColumn: `${landing.col} / span ${landing.w}`,
                    gridRow: `${landing.row} / span ${landing.h}`,
                  }}
                >
                  {footprintLabel}
                </div>
              )}

              {frames.map((widget) => (
                <WidgetFrame
                  key={widget.id}
                  widget={widget}
                  savedWidth={
                    (canArrange ? undefined : savedWidths.get(widget.id)) ??
                    widget.size.w
                  }
                  isEditing={canEdit}
                  isSelected={canEdit && selection.ids.includes(widget.id)}
                  isDragging={drag?.kind === "move" && drag.id === widget.id}
                  isResizing={isResizing && drag?.id === widget.id}
                  isBad={!ghostValid && drag?.id === widget.id}
                  isNew={widget.id === newId}
                  isLeaving={leavingIds.has(widget.id)}
                  isTour={widget.id === tourWidgetId}
                  refused={
                    isResizing && drag?.id === widget.id ? refused : null
                  }
                  onPointerDown={startMove}
                  onResizePointerDown={startResize}
                  onSelect={handleSelect}
                  onEdit={handleEdit}
                  onRemove={handleRemove}
                />
              ))}

              {marquee.box && (
                <div
                  className="widget-canvas__marquee"
                  style={{
                    left: marquee.box.x,
                    top: marquee.box.y,
                    width: marquee.box.w,
                    height: marquee.box.h,
                  }}
                  aria-hidden="true"
                />
              )}
            </div>
          </OverviewSeedContext.Provider>
        </HighlightContext.Provider>
      </TipEnabledContext.Provider>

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

      {(canEdit || toast) && (
        <OverviewSeedContext.Provider value={seed}>
          <EditLayer ref={layerRef}>
            {canEdit && (
              <CanvasEditor
                layout={layout}
                actions={editorActions}
                selection={selection}
                content={content}
                tray={tray}
                usedRows={used}
                target={target}
                onAdd={addFromList}
                popover={popover}
                onPopoverChange={setPopover}
                onTargetChange={setTarget}
                onHideToast={hideToast}
                narrow={narrow}
                onStartNew={(event, type) =>
                  startDrag(event, { kind: "new", type })
                }
                wasDragged={() => draggedRef.current}
                onShowTips={tourActions.showTips}
                isSaving={isSaving || isSavingProfile}
                onCancel={cancelEditing}
                onSave={onSave}
              />
            )}
            {tour && (
              <WidgetTour
                tour={tour}
                gridRef={gridRef}
                onNext={tourActions.next}
                onEnd={tourActions.end}
              />
            )}
            {toast && (
              <div
                className={cn("edit-layer__toast", {
                  "edit-layer__toast--top": isTrayOpen,
                })}
                style={toastStyle}
              >
                <CanvasToast
                  toast={toast}
                  canUndo={layout.canUndo}
                  onUndo={undoFromToast}
                />
              </div>
            )}
          </EditLayer>
        </OverviewSeedContext.Provider>
      )}
    </div>
  );
}
