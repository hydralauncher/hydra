import { useState, type PointerEvent as ReactPointerEvent } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import { readingOrder, type OverlapMap } from "../layout/grid-model";
import type { LayoutWidget, WidgetType } from "../layout/layout-document";
import type { useProfileLayout } from "../layout/use-profile-layout";
import { EditBar, type EditBarPopover } from "../edit/edit-bar";
import { EditTray, type TrayBox } from "../edit/edit-tray";
import { MultiPanel } from "../edit/multi-panel";
import { WidgetSettingsPanel } from "../edit/widget-settings-panel";
import { WidgetsPanel } from "../edit/widgets-panel";
import { CanvasToast, type ToastState } from "./canvas-toast";
import { EditLayer } from "./edit-layer";
import type { useSelection } from "./use-selection";
import type { CellTarget, useWidgetActions } from "./use-widget-actions";

interface CanvasEditorProps {
  layout: ReturnType<typeof useProfileLayout>;
  actions: ReturnType<typeof useWidgetActions>;
  selection: ReturnType<typeof useSelection>;
  usedRows: number;
  overlaps: OverlapMap;
  target: CellTarget | null;
  toast: ToastState | null;
  popover: EditBarPopover;
  onPopoverChange: (popover: EditBarPopover) => void;
  onTargetChange: (target: CellTarget | null) => void;
  onHideToast: () => void;
  onStartNew: (event: ReactPointerEvent, type: WidgetType) => void;
  wasDragged: () => boolean;
  narrow: boolean;
  onDone: () => void;
}

export function CanvasEditor({
  layout,
  actions,
  selection,
  usedRows,
  overlaps,
  target,
  toast,
  popover,
  onPopoverChange,
  onTargetChange,
  onHideToast,
  onStartNew,
  wasDragged,
  narrow,
  onDone,
}: Readonly<CanvasEditorProps>) {
  const { t } = useTranslation("user_profile");
  const [box, setBox] = useState<TrayBox | null>(null);
  const { widgets } = layout;
  const { ids, panel } = selection;
  const chosen = ids
    .map((id) => widgets.find((w) => w.id === id))
    .filter((w): w is LayoutWidget => Boolean(w));
  const single = chosen.length === 1 ? chosen[0] : null;
  const isMulti = chosen.length > 1;
  const isSettings = !isMulti && panel === "widget" && Boolean(single);
  const isLibrary = !isMulti && !isSettings && panel === "library";

  const undo = () => {
    onHideToast();
    layout.undo();
  };

  const closeTray = () => {
    onTargetChange(null);
    selection.reset();
  };

  const leaveWidget = narrow ? closeTray : selection.deselect;
  const order = readingOrder(actions.placed);
  const position = single ? order.findIndex((p) => p.id === single.id) : -1;

  const renderTray = () => {
    if (isMulti) {
      return (
        <EditTray
          label={t("widgets_selected_label")}
          variant="multi"
          box={box}
          sheet={narrow}
          onBoxChange={setBox}
        >
          <MultiPanel
            widgets={chosen}
            onDrop={selection.toggle}
            onRemoveAll={() => {
              actions.removeMany(ids);
              selection.deselect();
            }}
            onClear={selection.deselect}
          />
        </EditTray>
      );
    }
    if (isSettings && single) {
      return (
        <EditTray
          label={t("widgets_settings_label")}
          variant="settings"
          box={box}
          sheet={narrow}
          onBoxChange={setBox}
        >
          <WidgetSettingsPanel
            key={single.id}
            widget={single}
            overlapsWith={[...(overlaps[single.id] ?? [])].map((id) => {
              const other = widgets.find((w) => w.id === id);
              return other ? actions.nameOf(other.type) : id;
            })}
            onBack={leaveWidget}
            onClose={closeTray}
            onChange={(patch) => actions.updateSettings(single.id, patch)}
            onSay={actions.say}
            onResize={(size) => actions.resizeTo(single.id, size)}
            onMoveToFree={() => actions.moveToFree(single.id)}
            order={
              narrow
                ? {
                    position: position + 1,
                    total: order.length,
                    onMove: (step) => actions.shiftOrder(single.id, step),
                  }
                : null
            }
            onRemove={() => {
              actions.removeMany([single.id]);
              leaveWidget();
            }}
          />
        </EditTray>
      );
    }
    if (isLibrary) {
      return (
        <EditTray
          label={t("widgets_library_label")}
          variant="library"
          box={box}
          sheet={narrow}
          onBoxChange={setBox}
        >
          <WidgetsPanel
            placedTypes={new Set(widgets.map((w) => w.type))}
            target={target}
            onClearTarget={() => onTargetChange(null)}
            isTapToAdd={narrow}
            onAdd={(type) => {
              actions.add(type, target);
              if (narrow) closeTray();
            }}
            onDragStart={onStartNew}
            wasDragged={wasDragged}
            onClose={closeTray}
          />
        </EditTray>
      );
    }
    return null;
  };

  const tray = renderTray();

  return (
    <EditLayer>
      {tray}
      <div
        className={cn("edit-layer__dock", {
          "edit-layer__dock--sheet": narrow,
        })}
      >
        <EditBar
          compact={narrow}
          canUndo={layout.canUndo}
          canRedo={layout.canRedo}
          usedRows={usedRows}
          widgetCount={widgets.length}
          overlapCount={Object.keys(overlaps).length}
          highlightColor={layout.highlightColor}
          popover={popover}
          isLibraryOpen={isLibrary}
          isSaving={layout.isSaving}
          onPopoverChange={(next) => {
            onPopoverChange(next);
            if (next && isLibrary) selection.setPanel(null);
          }}
          onUndo={undo}
          onRedo={() => {
            onHideToast();
            layout.redo();
          }}
          onFix={actions.fixAll}
          onHighlight={layout.commitHighlight}
          onHighlightCheckpoint={layout.checkpoint}
          onHighlightPreview={layout.previewHighlight}
          onClearAll={() => {
            actions.clearAll();
            onPopoverChange(null);
            onTargetChange(null);
            selection.deselect();
          }}
          onToggleLibrary={() => {
            onTargetChange(null);
            onPopoverChange(null);
            selection.setIds([]);
            selection.setPanel(isLibrary ? null : "library");
          }}
          onDone={onDone}
        />
      </div>
      {toast && (
        <div
          className={
            tray
              ? "edit-layer__toast edit-layer__toast--top"
              : "edit-layer__toast"
          }
        >
          <CanvasToast toast={toast} canUndo={layout.canUndo} onUndo={undo} />
        </div>
      )}
    </EditLayer>
  );
}
