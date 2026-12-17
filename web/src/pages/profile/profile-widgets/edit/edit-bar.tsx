import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import {
  CheckCircleFillIcon,
  CheckIcon,
  PlusIcon,
  TrashIcon,
  UndoIcon,
  AlertFillIcon,
} from "@primer/octicons-react";
import cn from "classnames";
import { MAX_ROWS } from "../layout/layout-document";
import { HighlightPopover } from "./highlight-popover";

interface EditBarProps {
  canUndo: boolean;
  canRedo: boolean;
  usedRows: number;
  overlapCount: number;
  highlightColor: string;
  isLibraryOpen: boolean;
  notice: string | null;
  isSaving: boolean;
  onUndo: () => void;
  onRedo: () => void;
  onHighlight: (color: string) => void;
  onClear: () => void;
  onToggleLibrary: () => void;
  onDone: () => void;
}

export function EditBar({
  canUndo,
  canRedo,
  usedRows,
  overlapCount,
  highlightColor,
  isLibraryOpen,
  notice,
  isSaving,
  onUndo,
  onRedo,
  onHighlight,
  onClear,
  onToggleLibrary,
  onDone,
}: Readonly<EditBarProps>) {
  const { t } = useTranslation("user_profile");
  const [isHighlightOpen, setIsHighlightOpen] = useState(false);
  const highlightRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!isHighlightOpen) return;
    const close = (event: PointerEvent) => {
      if (!highlightRef.current?.contains(event.target as Node)) {
        setIsHighlightOpen(false);
      }
    };
    window.addEventListener("pointerdown", close);
    return () => window.removeEventListener("pointerdown", close);
  }, [isHighlightOpen]);

  const hasOverlap = overlapCount > 0;

  return createPortal(
    <div className="edit-bar" role="toolbar" aria-label={t("widgets_edit_bar")}>
      <div className="edit-bar__group">
        <button
          type="button"
          className="edit-bar__icon"
          disabled={!canUndo}
          onClick={onUndo}
          aria-label={t("widgets_undo")}
          title={t("widgets_undo")}
        >
          <UndoIcon size={16} />
        </button>
        <button
          type="button"
          className="edit-bar__icon edit-bar__icon--redo"
          disabled={!canRedo}
          onClick={onRedo}
          aria-label={t("widgets_redo")}
          title={t("widgets_redo")}
        >
          <UndoIcon size={16} />
        </button>
      </div>

      <div className="edit-bar__meter" aria-live="polite">
        <span
          className={cn("edit-bar__rows", {
            "edit-bar__rows--full": usedRows >= MAX_ROWS,
          })}
        >
          {t("widgets_rows_meter", { used: usedRows, max: MAX_ROWS })}
        </span>
        <span
          className={cn("edit-bar__status", {
            "edit-bar__status--bad": hasOverlap,
          })}
        >
          {hasOverlap ? (
            <AlertFillIcon size={12} />
          ) : (
            <CheckCircleFillIcon size={12} />
          )}
          {notice ??
            (hasOverlap
              ? t("widgets_overlaps", { count: overlapCount })
              : t("widgets_no_overlaps"))}
        </span>
      </div>

      <div className="edit-bar__group" ref={highlightRef}>
        <button
          type="button"
          className={cn("edit-bar__button", {
            "edit-bar__button--active": isHighlightOpen,
          })}
          aria-expanded={isHighlightOpen}
          onClick={() => setIsHighlightOpen((open) => !open)}
        >
          <span
            className="edit-bar__dot"
            style={{ background: highlightColor }}
          />
          {t("widgets_highlight")}
        </button>
        {isHighlightOpen && (
          <HighlightPopover color={highlightColor} onChange={onHighlight} />
        )}
      </div>

      <button type="button" className="edit-bar__button" onClick={onClear}>
        <TrashIcon size={14} />
        {t("widgets_clear_all")}
      </button>

      <button
        type="button"
        className={cn("edit-bar__button", {
          "edit-bar__button--active": isLibraryOpen,
        })}
        aria-pressed={isLibraryOpen}
        onClick={onToggleLibrary}
      >
        <PlusIcon size={14} />
        {t("widgets_add")}
      </button>

      <button
        type="button"
        className="edit-bar__button edit-bar__button--primary"
        disabled={isSaving}
        onClick={onDone}
      >
        <CheckIcon size={14} />
        {isSaving ? t("widgets_saving") : t("widgets_done")}
      </button>
    </div>,
    document.body
  );
}
