import { useCallback, useRef } from "react";
import { useTranslation } from "react-i18next";
import { CheckIcon, PlusIcon } from "@primer/octicons-react";
import cn from "classnames";
import { Button } from "@renderer/components";
import { MAX_ROWS } from "../layout/layout-document";
import { ClearAllButton } from "./clear-all-button";
import { HighlightPopover } from "./highlight-popover";
import { useDismiss } from "./use-dismiss";
import "./edit-bar.scss";

export type EditBarPopover = "highlight" | "clear" | null;

interface EditBarProps {
  compact: boolean;
  canUndo: boolean;
  canRedo: boolean;
  usedRows: number;
  widgetCount: number;
  overlapCount: number;
  highlightColor: string;
  popover: EditBarPopover;
  isLibraryOpen: boolean;
  isSaving: boolean;
  onPopoverChange: (popover: EditBarPopover) => void;
  onUndo: () => void;
  onRedo: () => void;
  onFix: () => void;
  onHighlight: (color: string) => void;
  onHighlightCheckpoint: () => void;
  onHighlightPreview: (color: string) => void;
  onClearAll: () => void;
  onToggleLibrary: () => void;
  onDone: () => void;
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

export function EditBar({
  compact,
  canUndo,
  canRedo,
  usedRows,
  widgetCount,
  overlapCount,
  highlightColor,
  popover,
  isLibraryOpen,
  isSaving,
  onPopoverChange,
  onUndo,
  onRedo,
  onFix,
  onHighlight,
  onHighlightCheckpoint,
  onHighlightPreview,
  onClearAll,
  onToggleLibrary,
  onDone,
}: Readonly<EditBarProps>) {
  const { t } = useTranslation("user_profile");
  const highlightRef = useRef<HTMLDivElement>(null);
  const isHighlightOpen = popover === "highlight";
  const closePopover = useCallback(
    () => onPopoverChange(null),
    [onPopoverChange]
  );
  useDismiss(isHighlightOpen, highlightRef, closePopover);

  const rowsShown = Math.max(usedRows, 1);

  return (
    <div
      className={cn("edit-bar", { "edit-bar--compact": compact })}
      role="toolbar"
      aria-label={t("widgets_edit_bar")}
    >
      {!compact && (
        <>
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
          <span className="edit-bar__sep" />
          <div className="edit-bar__meter">
            <div className="edit-bar__meter-track">
              <div
                className="edit-bar__meter-fill"
                style={{
                  width: `${Math.round((rowsShown / MAX_ROWS) * 100)}%`,
                }}
              />
            </div>
            {t("widgets_rows_meter", { used: rowsShown, max: MAX_ROWS })}
          </div>
          <span className="edit-bar__sep" />
          {overlapCount > 0 ? (
            <div className="edit-bar__conflict" role="status">
              {t("widgets_overlaps", { count: overlapCount })}
              <button type="button" onClick={onFix}>
                {t("widgets_fix")}
              </button>
            </div>
          ) : (
            <span className="edit-bar__ok">
              <CheckIcon size={16} />
              {t("widgets_no_overlaps")}
            </span>
          )}
          <span className="edit-bar__sep" />
        </>
      )}
      <div className="edit-bar__anchor" ref={highlightRef}>
        <Button
          theme="outline"
          className={cn({ "edit-bar__on": isHighlightOpen })}
          aria-expanded={isHighlightOpen}
          aria-haspopup="dialog"
          onClick={() => onPopoverChange(isHighlightOpen ? null : "highlight")}
        >
          <span
            className="edit-bar__dot"
            style={{ background: highlightColor }}
          />
          {t("widgets_highlight")}
        </Button>
        {isHighlightOpen && (
          <HighlightPopover
            color={highlightColor}
            onChange={onHighlight}
            onCheckpoint={onHighlightCheckpoint}
            onPreview={onHighlightPreview}
          />
        )}
      </div>
      <span className="edit-bar__sep" />
      <ClearAllButton
        count={widgetCount}
        open={popover === "clear"}
        onOpenChange={(open) => onPopoverChange(open ? "clear" : null)}
        onConfirm={onClearAll}
      />
      <Button
        theme="outline"
        className={cn({ "edit-bar__on": isLibraryOpen })}
        aria-expanded={isLibraryOpen}
        onClick={onToggleLibrary}
      >
        <PlusIcon size={16} />
        {t("widgets_add")}
      </Button>
      {compact && <span className="edit-bar__spacer" />}
      <Button
        theme="primary"
        aria-disabled={isSaving}
        onClick={() => !isSaving && onDone()}
      >
        {isSaving ? t("widgets_saving") : t("widgets_done")}
      </Button>
    </div>
  );
}
