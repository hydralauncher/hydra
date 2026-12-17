import {
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";
import { PANEL_MIN_VISIBLE_HEIGHT } from "../canvas/canvas-constants";

interface FloatingPanelProps {
  label: string;
  className?: string;
  header: ReactNode;
  children: ReactNode;
}

interface Position {
  left: number;
  top: number;
}

export function FloatingPanel({
  label,
  className,
  header,
  children,
}: Readonly<FloatingPanelProps>) {
  const ref = useRef<HTMLElement>(null);
  const [position, setPosition] = useState<Position | null>(null);

  const startDrag = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.button !== 0 || !ref.current) return;
    if ((event.target as HTMLElement).closest("button, input")) return;
    const box = ref.current.getBoundingClientRect();
    const dx = event.clientX - box.left;
    const dy = event.clientY - box.top;
    const move = (ev: PointerEvent) => {
      setPosition({
        left: Math.min(
          Math.max(0, ev.clientX - dx),
          window.innerWidth - box.width
        ),
        top: Math.min(
          Math.max(0, ev.clientY - dy),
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

  return createPortal(
    <section
      ref={ref}
      className={`floating-panel ${className ?? ""}`}
      aria-label={label}
      style={position ?? undefined}
      data-positioned={position ? "true" : undefined}
    >
      <div className="floating-panel__header" onPointerDown={startDrag}>
        {header}
      </div>
      <div className="floating-panel__body">{children}</div>
    </section>,
    document.body
  );
}
