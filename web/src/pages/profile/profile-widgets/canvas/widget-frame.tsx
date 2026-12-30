import {
  memo,
  useRef,
  type CSSProperties,
  type KeyboardEvent as ReactKeyboardEvent,
  type MouseEvent as ReactMouseEvent,
  type PointerEvent as ReactPointerEvent,
} from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import { PencilIcon, TrashIcon } from "@primer/octicons-react";
import { sizeLabel, type WidgetSize } from "../layout/grid-model";
import type { LayoutWidget } from "../layout/layout-document";
import { widgetSpec } from "../registry/widget-registry";
import { usePreviewedWidget } from "../widgets/use-previewed-widget";
import { useStillContent } from "./use-still-content";
import { hoverKind } from "./widget-hover";
import "./widget-frame.scss";
import "./widget-hover.scss";

interface WidgetFrameProps {
  widget: LayoutWidget;
  savedWidth: number;
  isEditing: boolean;
  isSelected: boolean;
  isDragging: boolean;
  isResizing: boolean;
  isBad: boolean;
  isNew: boolean;
  isLeaving: boolean;
  isTour: boolean;
  refused: WidgetSize | null;
  onPointerDown: (event: ReactPointerEvent, widget: LayoutWidget) => void;
  onResizePointerDown: (event: ReactPointerEvent, widget: LayoutWidget) => void;
  onSelect: (widget: LayoutWidget, additive: boolean) => void;
  onEdit: (widget: LayoutWidget) => void;
  onRemove: (widget: LayoutWidget) => void;
}

function GripIcon() {
  return (
    <svg viewBox="0 0 16 16" width={16} height={16} aria-hidden>
      <circle cx="6" cy="4" r="1.2" />
      <circle cx="10" cy="4" r="1.2" />
      <circle cx="6" cy="8" r="1.2" />
      <circle cx="10" cy="8" r="1.2" />
      <circle cx="6" cy="12" r="1.2" />
      <circle cx="10" cy="12" r="1.2" />
    </svg>
  );
}

export const WidgetFrame = memo(function WidgetFrame({
  widget,
  savedWidth,
  isEditing,
  isSelected,
  isDragging,
  isResizing,
  isBad,
  isNew,
  isLeaving,
  isTour,
  refused,
  onPointerDown,
  onResizePointerDown,
  onSelect,
  onEdit,
  onRemove,
}: Readonly<WidgetFrameProps>) {
  const { t } = useTranslation("user_profile");
  const spec = widgetSpec(widget.type);
  const isHidden = spec.useIsHidden?.() ?? false;
  const { shown, waited } = usePreviewedWidget(widget, isEditing);
  const frameRef = useRef<HTMLElement>(null);
  useStillContent(frameRef, isEditing);
  if (isHidden && !isEditing) return null;

  const name = t(`widget_${widget.type}_name`);
  const style: CSSProperties = {
    gridColumn: `${widget.pos.col} / span ${widget.size.w}`,
    gridRow: `${widget.pos.row} / span ${widget.size.h}`,
  };
  const Component = spec.Component;

  const handleKeyDown = (event: ReactKeyboardEvent) => {
    if (event.target !== event.currentTarget) return;
    if (event.key !== "Enter" && event.key !== " ") return;
    event.preventDefault();
    onSelect(widget, false);
  };

  const edit = (event: ReactMouseEvent) => {
    event.stopPropagation();
    onEdit(widget);
  };

  const remove = (event: ReactMouseEvent) => {
    event.stopPropagation();
    onRemove(widget);
  };

  return (
    <>
      {isEditing && !isLeaving && (
        <div
          className="widget-frame__hold"
          style={style}
          aria-hidden="true"
          onPointerDown={(e) => onPointerDown(e, widget)}
          onClick={(e) => onSelect(widget, e.shiftKey)}
        />
      )}
      <article
        ref={frameRef}
        className={cn("widget-frame", {
          "widget-frame--flush": spec.flush,
          "widget-frame--editing": isEditing,
          "widget-frame--selected": isEditing && isSelected,
          "widget-frame--bad": isBad,
          "widget-frame--lift": isDragging,
          "widget-frame--sizing": isResizing,
          "widget-frame--new": isNew,
          "widget-frame--tour": isTour,
          "widget-frame--arriving": waited,
          "widget-frame--highlight": spec.usesHighlight,
        })}
        style={style}
        data-wid={widget.id}
        inert={isLeaving}
        data-hover={isEditing ? undefined : (hoverKind(widget) ?? undefined)}
        onPointerDown={isEditing ? (e) => onPointerDown(e, widget) : undefined}
        onDragStart={isEditing ? (e) => e.preventDefault() : undefined}
        onClick={isEditing ? (e) => onSelect(widget, e.shiftKey) : undefined}
        onKeyDown={isEditing ? handleKeyDown : undefined}
        tabIndex={isEditing ? 0 : undefined}
        aria-label={isEditing ? name : undefined}
      >
        {!Component && <div className="widget-frame__placeholder">{name}</div>}
        {Component && shown && (
          <Component
            widgetId={shown.id}
            settings={shown.settings}
            size={shown.size}
            savedWidth={savedWidth}
            isEditing={isEditing}
          />
        )}
        {isEditing && (
          <>
            <div className="widget-frame__bar">
              <span
                className="widget-frame__grip"
                title={t("widget_drag_move")}
                aria-hidden
              >
                <GripIcon />
              </span>
              <span className="widget-frame__name" title={name}>
                {name}
              </span>
              <button
                type="button"
                className="widget-frame__action"
                onClick={edit}
                aria-label={t("widget_edit_named", { name })}
                title={t("widget_edit")}
              >
                <PencilIcon size={16} />
              </button>
              <button
                type="button"
                className="widget-frame__action widget-frame__action--remove"
                onClick={remove}
                aria-label={t("widget_remove_named", { name })}
                title={t("widget_remove")}
              >
                <TrashIcon size={16} />
              </button>
            </div>
            {isBad && (
              <span className="widget-frame__bad">{t("widget_no_space")}</span>
            )}
            {isResizing && (
              <span
                key={sizeLabel(...(refused ?? [widget.size.w, widget.size.h]))}
                className={cn("widget-frame__size", {
                  "widget-frame__size--refused": refused,
                })}
              >
                {refused
                  ? `${t("widget_no_space")} · ${sizeLabel(...refused)}`
                  : sizeLabel(widget.size.w, widget.size.h)}
              </span>
            )}
            {spec.sizes.length > 1 && (
              <span
                className="widget-frame__resize"
                title={t("widget_resize")}
                aria-hidden
                onPointerDown={(e) => onResizePointerDown(e, widget)}
                onClick={(e) => e.stopPropagation()}
              />
            )}
          </>
        )}
      </article>
    </>
  );
});
