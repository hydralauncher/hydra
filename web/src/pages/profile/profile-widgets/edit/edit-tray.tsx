import {
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
  type ReactNode,
} from "react";
import cn from "classnames";
import "./edit-tray.scss";

export interface TrayBox {
  x: number;
  y: number;
  w?: number;
  h?: number;
}

export type TrayVariant = "library" | "settings" | "multi";

interface EditTrayProps {
  label: string;
  variant: TrayVariant;
  box: TrayBox | null;
  sheet: boolean;
  onBoxChange: (box: TrayBox) => void;
  children: ReactNode;
}

const MIN_WIDTH = 380;
const MIN_HEIGHT = 320;
const NO_DRAG = 'button, input, textarea, a, [role="radio"], [role="tab"]';

const clamp = (value: number, min: number, max: number) =>
  Math.max(min, Math.min(max, value));

export function EditTray({
  label,
  variant,
  box: savedBox,
  sheet,
  onBoxChange,
  children,
}: Readonly<EditTrayProps>) {
  const box = sheet ? null : savedBox;
  const ref = useRef<HTMLDivElement>(null);
  const [isSettled, setIsSettled] = useState(false);

  const measure = () => {
    const tray = ref.current;
    const area = tray?.parentElement?.getBoundingClientRect();
    if (!tray || !area) return null;
    const rect = tray.getBoundingClientRect();
    return {
      tray,
      area,
      rect,
      x: rect.left - area.left,
      y: rect.top - area.top,
    };
  };

  const pin = (tray: HTMLElement, x: number, y: number) => {
    tray.style.left = `${x}px`;
    tray.style.top = `${y}px`;
    tray.style.bottom = "auto";
    tray.style.translate = "none";
  };

  const track = (
    tray: HTMLElement,
    onMove: (event: PointerEvent) => void,
    onEnd: (event: PointerEvent) => void
  ) => {
    tray.classList.add("edit-tray--moving");
    const up = (event: PointerEvent) => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", up);
      tray.classList.remove("edit-tray--moving");
      onEnd(event);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", up);
  };

  const handleMoveStart = (event: ReactPointerEvent) => {
    if (sheet || event.button !== 0) return;
    const target = event.target as HTMLElement;
    if (!target.closest(".edit-tray__grip, .tray-panel__head")) return;
    if (target.closest(NO_DRAG)) return;
    const start = measure();
    if (!start) return;
    event.preventDefault();
    const { tray, area, rect } = start;
    const ox = event.clientX - rect.left;
    const oy = event.clientY - rect.top;
    const place = (e: PointerEvent) => ({
      x: Math.round(
        clamp(e.clientX - area.left - ox, 0, area.width - rect.width)
      ),
      y: Math.round(
        clamp(e.clientY - area.top - oy, 0, area.height - rect.height)
      ),
    });
    track(
      tray,
      (e) => {
        const next = place(e);
        pin(tray, next.x, next.y);
      },
      (e) => onBoxChange({ ...box, ...place(e) })
    );
  };

  const handleResizeStart = (event: ReactPointerEvent) => {
    if (event.button !== 0) return;
    event.preventDefault();
    event.stopPropagation();
    const start = measure();
    if (!start) return;
    const { tray, area, rect, x, y } = start;
    pin(tray, x, y);
    const size = (e: PointerEvent) => ({
      w: Math.round(
        Math.max(
          MIN_WIDTH,
          Math.min(area.width - x, rect.width + e.clientX - event.clientX)
        )
      ),
      h: Math.round(
        Math.max(
          MIN_HEIGHT,
          Math.min(area.height - y, rect.height + e.clientY - event.clientY)
        )
      ),
    });
    track(
      tray,
      (e) => {
        const next = size(e);
        tray.style.width = `${next.w}px`;
        tray.style.height = `${next.h}px`;
      },
      (e) => onBoxChange({ x, y, ...size(e) })
    );
  };

  const style = box
    ? {
        left: box.x,
        top: box.y,
        bottom: "auto",
        translate: "none",
        ...(box.w ? { width: box.w, height: box.h } : {}),
      }
    : undefined;

  return (
    <div
      ref={ref}
      className={cn("edit-tray", `edit-tray--${variant}`, {
        "edit-tray--sized": Boolean(box?.w),
        "edit-tray--settled": isSettled,
        "edit-tray--sheet": sheet,
      })}
      style={style}
      role="dialog"
      aria-label={label}
      onPointerDown={handleMoveStart}
      onAnimationEnd={(event) => {
        if (event.target === event.currentTarget) setIsSettled(true);
      }}
    >
      <div className="edit-tray__grip" aria-hidden="true" />
      {children}
      {!sheet && (
        <span
          className="edit-tray__resize"
          aria-hidden="true"
          onPointerDown={handleResizeStart}
        />
      )}
    </div>
  );
}
