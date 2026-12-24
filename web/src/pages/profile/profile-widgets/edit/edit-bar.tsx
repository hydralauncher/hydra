import { useCallback, useRef, type Ref } from "react";
import { useTranslation } from "react-i18next";
import { CheckIcon, PlusIcon, QuestionIcon } from "@primer/octicons-react";
import cn from "classnames";
import { Button } from "@renderer/components";
import { maxRows } from "../layout/layout-rules";
import { ClearAllButton } from "./clear-all-button";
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
  onClearAll: () => void;
  onToggleLibrary: () => void;
  onShowTips: () => void;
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
  addRef,
  compact,
  canUndo,
  canRedo,
  usedRows: rowsNow,
  widgetCount,
  overlapCount: overlapsNow,
  highlightColor,
  popover,
  isLibraryOpen,
  isSaving,
  onPopoverChange,
  onUndo,
  onRedo,
  onFix,
  onHighlight,
  onClearAll,
  onToggleLibrary,
  onShowTips,
  onDone,
}: Readonly<EditBarProps>) {
  const { t, i18n } = useTranslation("user_profile");
  const highlightRef = useRef<HTMLDivElement>(null);
  const isHighlightOpen = popover === "highlight";
  const closePopover = useCallback(
    () => onPopoverChange(null),
    [onPopoverChange]
  );
  useDismiss(isHighlightOpen, highlightRef, closePopover);

  const { usedRows, overlapCount, isShownSaving } = useSavingLook(isSaving, {
    usedRows: rowsNow,
    overlapCount: overlapsNow,
  });
  const rowsShown = Math.max(usedRows, 1);
  const rowsText = t("widgets_rows_meter", {
    used: rowsShown,
    max: maxRows(),
  });
  const overlapsText = t("widgets_overlaps", { count: overlapCount });
  const { ref: barRef, fit } = useBarFit(
    compact,
    [i18n.language, overlapCount, isShownSaving, rowsText].join("|")
  );
  const titleFrom = (level: number, text: string) =>
    fit >= level ? text : undefined;

  return (
    <div
      ref={barRef}
      className={cn("edit-bar", { "edit-bar--compact": compact })}
      data-fit={fit}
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
          <div className="edit-bar__meter" title={titleFrom(5, rowsText)}>
            <div className="edit-bar__meter-track">
              <div
                className="edit-bar__meter-fill"
                style={{
                  width: `${Math.round((rowsShown / maxRows()) * 100)}%`,
                }}
              />
            </div>
            <span className="edit-bar__rows">{rowsText}</span>
            <span className="edit-bar__rows-short" aria-hidden="true">
              {rowsShown}/{maxRows()}
            </span>
          </div>
          <span className="edit-bar__sep" />
          {overlapCount > 0 ? (
            <div
              className="edit-bar__conflict"
              role="status"
              title={titleFrom(7, overlapsText)}
            >
              <span className="edit-bar__conflict-text">{overlapsText}</span>
              <span className="edit-bar__conflict-short" aria-hidden="true">
                {overlapCount}
              </span>
              <button type="button" onClick={onFix}>
                {t("widgets_fix")}
              </button>
            </div>
          ) : (
            <span
              className="edit-bar__ok"
              title={titleFrom(2, t("widgets_no_overlaps"))}
            >
              <CheckIcon size={16} />
              <span className="edit-bar__ok-text">
                {t("widgets_no_overlaps")}
              </span>
            </span>
          )}
          <span className="edit-bar__sep" />
        </>
      )}
      <div className="edit-bar__anchor" ref={highlightRef}>
        <Button
          theme="outline"
          data-tour="highlight"
          className={cn({ "edit-bar__on": isHighlightOpen })}
          aria-expanded={isHighlightOpen}
          aria-haspopup="dialog"
          aria-label={t("widgets_highlight")}
          title={titleFrom(compact ? 0 : 4, t("widgets_highlight"))}
          onClick={() => onPopoverChange(isHighlightOpen ? null : "highlight")}
        >
          <span
            className="edit-bar__dot"
            style={{ background: highlightColor }}
          />
          <span className="edit-bar__label">{t("widgets_highlight")}</span>
        </Button>
        {isHighlightOpen && (
          <HighlightPopover color={highlightColor} onChange={onHighlight} />
        )}
      </div>
      <span className="edit-bar__sep" />
      <ClearAllButton
        count={widgetCount}
        title={titleFrom(3, t("widgets_clear_all"))}
        open={popover === "clear"}
        onOpenChange={(open) => onPopoverChange(open ? "clear" : null)}
        onConfirm={onClearAll}
      />
      {!compact && (
        <Button
          theme="outline"
          data-tour="tips"
          className="edit-bar__icon edit-bar__ghost"
          aria-label={t("widgets_tips")}
          title={t("widgets_tips")}
          onClick={onShowTips}
        >
          <QuestionIcon size={16} />
        </Button>
      )}
      <Button
        ref={addRef}
        data-tour="add"
        theme="outline"
        className={cn({ "edit-bar__on": isLibraryOpen })}
        aria-expanded={isLibraryOpen}
        aria-label={t("widgets_add")}
        title={titleFrom(6, t("widgets_add"))}
        onClick={onToggleLibrary}
      >
        <PlusIcon size={16} />
        <span className="edit-bar__add-text">{t("widgets_add")}</span>
      </Button>
      {compact && <span className="edit-bar__spacer" />}
      <Button
        theme="primary"
        aria-disabled={isShownSaving}
        onClick={() => !isSaving && onDone()}
      >
        {isShownSaving ? t("widgets_saving") : t("widgets_done")}
      </Button>
    </div>
  );
}
