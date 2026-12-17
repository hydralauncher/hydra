import type {
  CSSProperties,
  KeyboardEvent as ReactKeyboardEvent,
  PointerEvent as ReactPointerEvent,
} from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import type { LayoutWidget } from "../layout/layout-document";
import { widgetSpec } from "../registry/widget-registry";

interface WidgetFrameProps {
  widget: LayoutWidget;
  isEditing: boolean;
  isSelected: boolean;
  isDragging: boolean;
  isResizing: boolean;
  onPointerDown: (event: ReactPointerEvent, widget: LayoutWidget) => void;
  onResizePointerDown: (event: ReactPointerEvent, widget: LayoutWidget) => void;
  onSelect: (widget: LayoutWidget) => void;
}

export function WidgetFrame({
  widget,
  isEditing,
  isSelected,
  isDragging,
  isResizing,
  onPointerDown,
  onResizePointerDown,
  onSelect,
}: Readonly<WidgetFrameProps>) {
  const { t } = useTranslation("user_profile");
  const spec = widgetSpec(widget.type);
  const isHidden = spec.useIsHidden?.() ?? false;
  if (isHidden && !isEditing) return null;

  const style: CSSProperties = {
    gridColumn: `${widget.pos.col} / span ${widget.size.w}`,
    gridRow: `${widget.pos.row} / span ${widget.size.h}`,
  };
  const Component = spec.Component;

  const handleKeyDown = (event: ReactKeyboardEvent) => {
    if (event.target !== event.currentTarget) return;
    if (event.key !== "Enter" && event.key !== " ") return;
    event.preventDefault();
    onSelect(widget);
  };

  return (
    <article
      className={cn("widget-frame", {
        "widget-frame--editing": isEditing,
        "widget-frame--selected": isSelected,
        "widget-frame--dragging": isDragging,
        "widget-frame--resizing": isResizing,
        "widget-frame--highlight": spec.usesHighlight,
      })}
      style={style}
      data-wid={widget.id}
      onPointerDown={isEditing ? (e) => onPointerDown(e, widget) : undefined}
      onClick={isEditing ? () => onSelect(widget) : undefined}
      onKeyDown={isEditing ? handleKeyDown : undefined}
      tabIndex={isEditing ? 0 : undefined}
      aria-label={isEditing ? t(`widget_${widget.type}_name`) : undefined}
    >
      <div className="widget-frame__content">
        <Component
          settings={widget.settings}
          size={widget.size}
          isEditing={isEditing}
        />
      </div>
      {isEditing && (
        <>
          <span className="widget-frame__tag">
            {t(`widget_${widget.type}_name`)} · {widget.size.w}×{widget.size.h}
          </span>
          <button
            type="button"
            className="widget-frame__handle"
            aria-label={t("widget_resize")}
            title={t("widget_resize")}
            onPointerDown={(e) => onResizePointerDown(e, widget)}
            onClick={(e) => e.stopPropagation()}
          />
        </>
      )}
    </article>
  );
}
