import {
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
  type ReactNode,
} from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import { EditProfileMedia } from "../../edit-profile-modal/edit-profile-media";
import { readingOrder, type OverlapMap } from "../layout/grid-model";
import type { WidgetType } from "../layout/layout-document";
import type { useProfileLayout } from "../layout/use-profile-layout";
import type { StatsGame } from "../registry/widget-registry";
import { EditBar, type EditBarPopover } from "../edit/edit-bar";
import { EditTray } from "../edit/edit-tray";
import { MultiPanel } from "../edit/multi-panel";
import { useTrayFocus } from "../edit/use-tray-focus";
import { WidgetSettingsPanel } from "../edit/widget-settings-panel";
import { WidgetsPanel } from "../edit/widgets-panel";
import type { TrayContent, TrayVariant, useSelection } from "./use-selection";
import type { useTrayPlacement } from "./use-tray-placement";
import type { CellTarget, useWidgetActions } from "./use-widget-actions";

const TRAY_LABELS: Record<TrayVariant, string> = {
  library: "widgets_library_label",
  settings: "widgets_settings_label",
  multi: "widgets_selected_label",
  avatar: "edit_profile_tab_avatar",
  banner: "edit_profile_tab_banner",
};

interface CanvasEditorProps {
  layout: ReturnType<typeof useProfileLayout>;
  actions: ReturnType<typeof useWidgetActions>;
  selection: ReturnType<typeof useSelection>;
  content: TrayContent;
  tray: ReturnType<typeof useTrayPlacement>;
  usedRows: number;
  overlaps: OverlapMap;
  target: CellTarget | null;
  onAdd: (type: WidgetType, source: HTMLElement | null) => void;
  popover: EditBarPopover;
  onPopoverChange: (popover: EditBarPopover) => void;
  onTargetChange: (target: CellTarget | null) => void;
  onHideToast: () => void;
  onStartNew: (event: ReactPointerEvent, type: WidgetType) => void;
  wasDragged: () => boolean;
  narrow: boolean;
  onShowTips: () => void;
  isSaving: boolean;
  onCancel: () => void;
  onSave: () => void;
}

export function CanvasEditor({
  layout,
  actions,
  selection,
  content,
  tray,
  usedRows,
  overlaps,
  target,
  onAdd,
  popover,
  onPopoverChange,
  onTargetChange,
  onHideToast,
  onStartNew,
  wasDragged,
  narrow,
  onShowTips,
  isSaving,
  onCancel,
  onSave,
}: Readonly<CanvasEditorProps>) {
  const { t } = useTranslation("user_profile");
  const [openGames, setOpenGames] = useState<ReadonlySet<StatsGame>>(
    () => new Set()
  );
  const toggleGame = (game: StatsGame) =>
    setOpenGames((current) => {
      const next = new Set(current);
      if (!next.delete(game)) next.add(game);
      return next;
    });
  const { widgets } = layout;
  const { ids, behind } = selection;
  const { variant, chosen } = content;
  const single = chosen.length === 1 ? chosen[0] : null;
  const isLibrary = variant === "library";
  const hasList = isLibrary || behind === "library";
  const listRef = useRef<ReactNode>(null);
  const tileRef = useRef<HTMLElement | null>(null);
  const shownVariant = narrow || tray.box ? variant : null;
  const { trayRef, addRef, onFocus, onBlur } = useTrayFocus(
    shownVariant,
    variant === "settings" && single ? single.id : null
  );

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

  const renderSelected = () => {
    if (variant === "avatar" || variant === "banner") {
      return <EditProfileMedia key={variant} kind={variant} />;
    }
    if (variant === "multi") {
      return (
        <MultiPanel
          widgets={chosen}
          onDrop={selection.toggle}
          onRemoveAll={() => {
            actions.removeMany(ids);
            selection.deselect();
          }}
          onClear={selection.deselect}
        />
      );
    }
    if (variant !== "settings" || !single) return null;
    return (
      <WidgetSettingsPanel
        key={single.id}
        widget={single}
        overlapsWith={[...(overlaps[single.id] ?? [])].map((id) => {
          const other = widgets.find((w) => w.id === id);
          return other ? actions.nameOf(other.type) : id;
        })}
        onBack={
          narrow
            ? closeTray
            : () => {
                selection.setIds([]);
                selection.setPanel("library");
              }
        }
        onDone={leaveWidget}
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
    );
  };

  if (isLibrary) {
    listRef.current = (
      <WidgetsPanel
        placedTypes={new Set(widgets.map((w) => w.type))}
        target={target}
        onClearTarget={() => onTargetChange(null)}
        isTapToAdd={narrow}
        onAdd={(type) => {
          onAdd(type, tileRef.current);
          if (narrow) closeTray();
        }}
        onDragStart={onStartNew}
        wasDragged={wasDragged}
        onClose={closeTray}
        openGames={openGames}
        onToggleGame={toggleGame}
      />
    );
  }

  return (
    <>
      {shownVariant && (
        <EditTray
          ref={trayRef}
          label={t(TRAY_LABELS[shownVariant])}
          variant={shownVariant}
          box={narrow ? null : tray.box}
          onBoxChange={tray.setByHand}
          onFocus={onFocus}
          onBlur={onBlur}
        >
          {hasList && (
            <div
              className={cn("edit-tray__view", {
                "edit-tray__view--behind": !isLibrary,
              })}
              inert={!isLibrary}
              onClickCapture={(event) => {
                tileRef.current = (event.target as HTMLElement).closest(
                  ".widget-tile"
                );
              }}
            >
              {listRef.current}
            </div>
          )}
          {!isLibrary && (
            <div
              className={cn("edit-tray__view", {
                "edit-tray__view--slide": hasList && variant === "settings",
              })}
            >
              {renderSelected()}
            </div>
          )}
        </EditTray>
      )}
      <div
        className={cn("edit-layer__dock", {
          "edit-layer__dock--sheet": narrow,
        })}
      >
        <EditBar
          addRef={addRef}
          compact={narrow}
          canUndo={layout.canUndo}
          canRedo={layout.canRedo}
          usedRows={usedRows}
          widgetCount={widgets.length}
          overlapCount={Object.keys(overlaps).length}
          highlightColor={layout.highlightColor}
          popover={popover}
          isLibraryOpen={isLibrary}
          isSaving={isSaving}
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
          onShowTips={onShowTips}
          onCancel={onCancel}
          onSave={onSave}
        />
      </div>
    </>
  );
}
