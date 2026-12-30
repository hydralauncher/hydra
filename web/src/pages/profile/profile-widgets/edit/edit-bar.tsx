import { useCallback, useRef, type Ref } from "react";
import { useTranslation } from "react-i18next";
import { PlusIcon, QuestionIcon } from "@primer/octicons-react";
import cn from "classnames";
import { Button } from "@renderer/components";
import { maxRows } from "../layout/layout-rules";
import { ClearAllButton } from "./clear-all-button";
import { EditBarSave } from "./edit-bar-save";
import { HighlightPopover } from "./highlight-popover";
import { useBarFit } from "./use-bar-fit";
import { useDismiss } from "./use-dismiss";
import { useSavingLook } from "./use-saving-look";
import "./edit-bar.scss";

export type EditBarPopover = "highlight" | "clear" | null;

interface EditBarProps {
  addRef: Ref<HTMLButtonElement>;
  compact: boolean;
  canUndo: boolean;
  canRedo: boolean;
  usedRows: number;
  widgetCount: number;
  highlightColor: string;
  popover: EditBarPopover;
  isLibraryOpen: boolean;
  isSaving: boolean;
  onPopoverChange: (popover: EditBarPopover) => void;
  onUndo: () => void;
  onRedo: () => void;
  onHighlight: (color: string) => void;
  onClearAll: () => void;
  onToggleLibrary: () => void;
  onShowTips: () => void;
  onCancel: () => void;
  onSave: () => void;
}

function HistoryIcon({ redo = false }: Readonly<{ redo?: boolean }>) {
  return (
    <svg
      className={cn("edit-bar__history", { "edit-bar__history--redo": redo })}
      viewBox="0 0 16 16"
      aria-hidden
    >
      <path d="M5.5 3 2.5 6l3 3" />
      <path d="M2.5 6h7a3.5 3.5 0 0 1 0 7H8" />
    </svg>
  );
}

const RING_LENGTH = 100;

function RowsRing({ share }: Readonly<{ share: number }>) {
  return (
    <svg className="edit-bar__ring" viewBox="0 0 20 20" aria-hidden>
      <circle cx="10" cy="10" r="7.5" />
      <circle
        cx="10"
        cy="10"
        r="7.5"
        pathLength={RING_LENGTH}
        strokeDasharray={`${Math.round(share * RING_LENGTH)} ${RING_LENGTH}`}
        transform="rotate(-90 10 10)"
      />
    </svg>
  );
}

export function EditBar({
  addRef,
  compact,
  canUndo,
  canRedo,
  usedRows: rowsNow,
  widgetCount,
  highlightColor,
  popover,
  isLibraryOpen,
  isSaving,
  onPopoverChange,
  onUndo,
  onRedo,
  onHighlight,
  onClearAll,
  onToggleLibrary,
  onShowTips,
  onCancel,
  onSave,
}: Readonly<EditBarProps>) {
  const { t, i18n } = useTranslation("user_profile");
  const highlightRef = useRef<HTMLDivElement>(null);
  const isHighlightOpen = popover === "highlight";
  const closePopover = useCallback(
    () => onPopoverChange(null),
    [onPopoverChange]
  );
  useDismiss(isHighlightOpen, highlightRef, closePopover);

  const { usedRows, isShownSaving } = useSavingLook(isSaving, rowsNow);
  const rowsShown = Math.max(usedRows, 1);
  const rowsText = t("widgets_rows_meter", {
    used: rowsShown,
    max: maxRows(),
  });
  const { ref: barRef, fit } = useBarFit(
    compact,
    [i18n.language, isShownSaving, rowsText].join("|")
  );

  return (
    <div
      ref={barRef}
      className={cn("edit-bar", { "edit-bar--compact": compact })}
      data-fit={fit}
      role="toolbar"
      aria-label={t("widgets_edit_bar")}
    >
      {!compact && (
        <div className="edit-bar__island">
          <Button
            theme="outline"
            className="edit-bar__icon"
            aria-disabled={!canUndo}
            onClick={() => canUndo && onUndo()}
            aria-label={t("widgets_undo")}
            title={t("widgets_undo_hint")}
          >
            <HistoryIcon />
          </Button>
          <Button
            theme="outline"
            className="edit-bar__icon"
            aria-disabled={!canRedo}
            onClick={() => canRedo && onRedo()}
            aria-label={t("widgets_redo")}
            title={t("widgets_redo_hint")}
          >
            <HistoryIcon redo />
          </Button>
          <div
            className="edit-bar__meter"
            title={fit >= 1 ? rowsText : undefined}
          >
            <RowsRing share={rowsShown / maxRows()} />
            <span className="edit-bar__rows">{rowsText}</span>
            <span className="edit-bar__rows-short" aria-hidden="true">
              {rowsShown}/{maxRows()}
            </span>
          </div>
        </div>
      )}
      <div className="edit-bar__island">
        <Button
          ref={addRef}
          data-tour="add"
          theme="outline"
          className={cn({ "edit-bar__on": isLibraryOpen })}
          aria-expanded={isLibraryOpen}
          aria-label={t("widgets_add")}
          title={fit >= 2 ? t("widgets_add") : undefined}
          onClick={onToggleLibrary}
        >
          <PlusIcon size={16} />
          <span className="edit-bar__add-text">{t("widgets_add")}</span>
        </Button>
        <div className="edit-bar__anchor" ref={highlightRef}>
          <Button
            theme="outline"
            data-tour="highlight"
            className={cn("edit-bar__icon", {
              "edit-bar__on": isHighlightOpen,
            })}
            aria-expanded={isHighlightOpen}
            aria-haspopup="dialog"
            aria-label={t("widgets_highlight")}
            title={t("widgets_highlight")}
            onClick={() =>
              onPopoverChange(isHighlightOpen ? null : "highlight")
            }
          >
            <span
              className="edit-bar__dot"
              style={{ background: highlightColor }}
            />
          </Button>
          {isHighlightOpen && (
            <HighlightPopover color={highlightColor} onChange={onHighlight} />
          )}
        </div>
        <ClearAllButton
          count={widgetCount}
          open={popover === "clear"}
          onOpenChange={(open) => onPopoverChange(open ? "clear" : null)}
          onConfirm={onClearAll}
        />
        {!compact && (
          <Button
            theme="outline"
            data-tour="tips"
            className="edit-bar__icon"
            aria-label={t("widgets_tips")}
            title={t("widgets_tips")}
            onClick={onShowTips}
          >
            <QuestionIcon size={16} />
          </Button>
        )}
      </div>
      <EditBarSave
        isSaving={isSaving}
        isShownSaving={isShownSaving}
        onCancel={onCancel}
        onSave={onSave}
      />
    </div>
  );
}
