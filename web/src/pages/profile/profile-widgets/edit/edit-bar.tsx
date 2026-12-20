import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import { CheckIcon, PlusIcon } from "@primer/octicons-react";
import cn from "classnames";
import { MAX_ROWS } from "../layout/layout-document";
import type { HighlightStyle } from "../layout/layout-document";
import { HighlightPopover } from "./highlight-popover";

interface EditBarProps {
  canUndo: boolean;
  canRedo: boolean;
  usedRows: number;
  overlapCount: number;
  highlightColor: string;
  highlightStyle: HighlightStyle;
  isLibraryOpen: boolean;
  isSaving: boolean;
  onUndo: () => void;
  onRedo: () => void;
  onFix: () => void;
  onHighlight: (color: string) => void;
  onHighlightStyle: (style: HighlightStyle) => void;
  onToggleLibrary: () => void;
  onDone: () => void;
}

export function EditBar({
  canUndo,
  canRedo,
  usedRows,
  overlapCount,
  highlightColor,
  highlightStyle,
  isLibraryOpen,
  isSaving,
  onUndo,
  onRedo,
  onFix,
  onHighlight,
  onHighlightStyle,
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
    window.addEventListener("pointerdown", close, true);
    return () => window.removeEventListener("pointerdown", close, true);
  }, [isHighlightOpen]);

  const rowsShown = Math.max(usedRows, 1);

  return createPortal(
    <div className="edit-bar" role="toolbar" aria-label={t("widgets_edit_bar")}>
      <button
        type="button"
        className="edit-bar__btn edit-bar__btn--icon"
        aria-disabled={!canUndo}
        onClick={() => canUndo && onUndo()}
        aria-label={t("widgets_undo")}
        title={t("widgets_undo_hint")}
      >
        <svg className="edit-bar__ics" viewBox="0 0 16 16" aria-hidden>
          <path d="M5.5 3 2.5 6l3 3" />
          <path d="M2.5 6h7a3.5 3.5 0 0 1 0 7H8" />
        </svg>
      </button>
      <button
        type="button"
        className="edit-bar__btn edit-bar__btn--icon"
        aria-disabled={!canRedo}
        onClick={() => canRedo && onRedo()}
        aria-label={t("widgets_redo")}
        title={t("widgets_redo_hint")}
      >
        <svg className="edit-bar__ics" viewBox="0 0 16 16" aria-hidden>
          <path d="m10.5 3 3 3-3 3" />
          <path d="M13.5 6h-7a3.5 3.5 0 0 0 0 7H8" />
        </svg>
      </button>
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
      <div className="edit-bar__hl" ref={highlightRef}>
        <button
          type="button"
          className={cn("edit-bar__btn", {
            "edit-bar__btn--on": isHighlightOpen,
          })}
          aria-expanded={isHighlightOpen}
          aria-haspopup="dialog"
          onClick={() => setIsHighlightOpen((open) => !open)}
        >
          <span
            className="edit-bar__dot"
            style={{ background: highlightColor }}
          />
          {t("widgets_highlight")}
        </button>
        {isHighlightOpen && (
          <HighlightPopover
            color={highlightColor}
            style={highlightStyle}
            onChange={onHighlight}
            onStyleChange={onHighlightStyle}
          />
        )}
      </div>
      <span className="edit-bar__sep" />
      <button
        type="button"
        className={cn("edit-bar__btn", { "edit-bar__btn--on": isLibraryOpen })}
        aria-expanded={isLibraryOpen}
        onClick={onToggleLibrary}
      >
        <PlusIcon size={16} />
        {t("widgets_add")}
      </button>
      <button
        type="button"
        className="edit-bar__btn edit-bar__btn--primary"
        aria-disabled={isSaving}
        onClick={() => !isSaving && onDone()}
      >
        {isSaving ? t("widgets_saving") : t("widgets_done")}
      </button>
    </div>,
    document.body
  );
}
