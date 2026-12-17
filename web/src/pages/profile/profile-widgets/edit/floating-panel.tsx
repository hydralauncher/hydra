import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import { XIcon } from "@primer/octicons-react";
import {
  PANEL_BOTTOM_INSET,
  PANEL_DEFAULT_MIN_HEIGHT,
  PANEL_EDGE_GAP,
  PANEL_MIN_VISIBLE_HEIGHT,
} from "../canvas/canvas-constants";

interface FloatingPanelProps {
  label: string;
  className?: string;
  width: number;
  minWidth?: number;
  minHeight?: number;
  resizable?: boolean;
  anchorWidgetId?: string;
  leading?: ReactNode;
  titles: ReactNode;
  footer?: ReactNode;
  onClose: () => void;
  children: ReactNode;
}

interface Box {
  left: number;
  top: number;
}

interface Size {
  width: number;
  height: number | null;
}

function clamp(value: number, min: number, max: number) {
  return Math.min(Math.max(min, value), Math.max(min, max));
}

function initialBox(
  panel: HTMLElement,
  anchorWidgetId: string | undefined
): Box {
  const box = panel.getBoundingClientRect();
  const maxLeft = window.innerWidth - box.width - PANEL_EDGE_GAP;
  const maxTop = window.innerHeight - box.height - PANEL_BOTTOM_INSET;
  const anchor = anchorWidgetId
    ? document.querySelector(`[data-wid="${anchorWidgetId}"]`)
    : null;
  if (!anchor) {
    return {
      left: clamp((window.innerWidth - box.width) / 2, PANEL_EDGE_GAP, maxLeft),
      top: clamp((window.innerHeight - box.height) / 2, PANEL_EDGE_GAP, maxTop),
    };
  }
  const rect = anchor.getBoundingClientRect();
  const right = rect.right + PANEL_EDGE_GAP;
  const left =
    right <= maxLeft ? right : rect.left - PANEL_EDGE_GAP - box.width;
  return {
    left: clamp(left, PANEL_EDGE_GAP, maxLeft),
    top: clamp(rect.top, PANEL_EDGE_GAP, maxTop),
  };
}

export function FloatingPanel({
  label,
  className,
  width,
  minWidth,
  minHeight,
  resizable,
  anchorWidgetId,
  leading,
  titles,
  footer,
  onClose,
  children,
}: Readonly<FloatingPanelProps>) {
  const { t } = useTranslation("user_profile");
  const ref = useRef<HTMLElement>(null);
  const [box, setBox] = useState<Box | null>(null);
  const [size, setSize] = useState<Size>({ width, height: null });

  useLayoutEffect(() => {
    if (ref.current) setBox(initialBox(ref.current, anchorWidgetId));
  }, [anchorWidgetId]);

  useEffect(() => {
    const reclamp = () => {
      const panel = ref.current;
      if (!panel) return;
      const rect = panel.getBoundingClientRect();
      const left = clamp(
        rect.left,
        0,
        window.innerWidth - rect.width - PANEL_EDGE_GAP
      );
      const top = clamp(
        rect.top,
        0,
        window.innerHeight - PANEL_MIN_VISIBLE_HEIGHT
      );
      if (left !== rect.left || top !== rect.top) setBox({ left, top });
    };
    window.addEventListener("resize", reclamp);
    return () => window.removeEventListener("resize", reclamp);
  }, []);

  const startDrag = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.button !== 0 || !ref.current) return;
    if ((event.target as HTMLElement).closest("button, input")) return;
    const rect = ref.current.getBoundingClientRect();
    const dx = event.clientX - rect.left;
    const dy = event.clientY - rect.top;
    const move = (ev: PointerEvent) => {
      setBox({
        left: clamp(ev.clientX - dx, 0, window.innerWidth - rect.width),
        top: clamp(
          ev.clientY - dy,
          0,
          window.innerHeight - PANEL_MIN_VISIBLE_HEIGHT
        ),
      });
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  };

  const startResize = (event: ReactPointerEvent<HTMLButtonElement>) => {
    if (event.button !== 0 || !ref.current) return;
    event.preventDefault();
    event.stopPropagation();
    const rect = ref.current.getBoundingClientRect();
    const startX = event.clientX;
    const startY = event.clientY;
    const move = (ev: PointerEvent) => {
      setSize({
        width: clamp(
          rect.width + ev.clientX - startX,
          minWidth ?? width,
          window.innerWidth - rect.left - PANEL_EDGE_GAP
        ),
        height: clamp(
          rect.height + ev.clientY - startY,
          minHeight ?? PANEL_DEFAULT_MIN_HEIGHT,
          window.innerHeight - rect.top - PANEL_BOTTOM_INSET
        ),
      });
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  };

  return createPortal(
    <section
      ref={ref}
      className={`floating-panel ${className ?? ""}`}
      aria-label={label}
      style={{
        width: size.width,
        height: size.height ?? undefined,
        left: box?.left ?? 0,
        top: box?.top ?? 0,
        visibility: box ? "visible" : "hidden",
      }}
    >
      <div className="floating-panel__header" onPointerDown={startDrag}>
        <span className="floating-panel__grip" aria-hidden="true" />
        {leading}
        <div className="floating-panel__titles">{titles}</div>
        <button
          type="button"
          className="floating-panel__icon"
          onClick={onClose}
          aria-label={t("widgets_close_panel")}
        >
          <XIcon size={16} />
        </button>
      </div>
      <div className="floating-panel__body">{children}</div>
      {footer && <div className="floating-panel__footer">{footer}</div>}
      {resizable && (
        <button
          type="button"
          className="floating-panel__resize"
          aria-label={t("widget_resize")}
          tabIndex={-1}
          onPointerDown={startResize}
        />
      )}
    </section>,
    document.body
  );
}
