import {
  useState,
  type FocusEvent as ReactFocusEvent,
  type PointerEvent as ReactPointerEvent,
  type ReactNode,
  type RefObject,
} from "react";
import cn from "classnames";
import type { TrayVariant } from "../canvas/use-selection";
import type { TrayBox } from "../canvas/use-tray-placement";
import { TRAY_WIDTH, type AreaRect } from "../canvas/tray-placement";
import { useContainedWheel } from "./use-contained-wheel";
import { useHeldMotion } from "./use-held-motion";
import "./edit-tray.scss";

interface EditTrayProps {
  ref: RefObject<HTMLDivElement | null>;
  label: string;
  variant: TrayVariant;
  box: TrayBox | null;
  onBoxChange?: (box: AreaRect) => void;
  onFocus?: (event: ReactFocusEvent<HTMLElement>) => void;
  onBlur?: (event: ReactFocusEvent<HTMLElement>) => void;
  children: ReactNode;
}

const MIN_HEIGHT = 320;
const MOVE_THRESHOLD = 6;
const NO_DRAG = 'button, input, textarea, a, [role="radio"], [role="tab"]';

const clamp = (value: number, min: number, max: number) =>
  Math.max(min, Math.min(max, value));

export function EditTray({
  ref,
  label,
  variant,
  box,
  onBoxChange,
  onFocus,
  onBlur,
  children,
}: Readonly<EditTrayProps>) {
  const sheet = box === null;
  const [enterSide] = useState(box?.side ?? null);
  const [isSettled, setIsSettled] = useState(false);
  useHeldMotion(ref, variant);
  useContainedWheel(ref);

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

  const track = (
    tray: HTMLElement,
    start: ReactPointerEvent,
    threshold: number,
    onMove: (event: PointerEvent) => void,
    onEnd: () => void
  ) => {
    let active = false;
    const move = (event: PointerEvent) => {
      const distance =
        Math.abs(event.clientX - start.clientX) +
        Math.abs(event.clientY - start.clientY);
      if (!active && distance < threshold) return;
      if (!active) tray.classList.add("edit-tray--moving");
      active = true;
      onMove(event);
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", up);
      if (!active) return;
      tray.classList.remove("edit-tray--moving");
      onEnd();
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", up);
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
    const next = {
      x: start.x,
      y: start.y,
      w: Math.round(rect.width),
      h: Math.round(rect.height),
    };
    track(
      tray,
      event,
      MOVE_THRESHOLD,
      (e) => {
        next.x = Math.round(
          clamp(e.clientX - area.left - ox, 0, area.width - rect.width)
        );
        next.y = Math.round(
          clamp(e.clientY - area.top - oy, 0, area.height - rect.height)
        );
        tray.style.left = `${next.x}px`;
        tray.style.top = `${next.y}px`;
      },
      () => onBoxChange?.(next)
    );
  };

  const handleResizeStart = (event: ReactPointerEvent) => {
    if (event.button !== 0) return;
    event.preventDefault();
    event.stopPropagation();
    const start = measure();
    if (!start) return;
    const { tray, area, rect, x, y } = start;
    const next = { x, y, w: rect.width, h: rect.height };
    track(
      tray,
      event,
      1,
      (e) => {
        next.w = Math.round(
          Math.max(
            TRAY_WIDTH,
            Math.min(area.width - x, rect.width + e.clientX - event.clientX)
          )
        );
        next.h = Math.round(
          Math.max(
            MIN_HEIGHT,
            Math.min(area.height - y, rect.height + e.clientY - event.clientY)
          )
        );
        tray.style.width = `${next.w}px`;
        tray.style.height = `${next.h}px`;
      },
      () => onBoxChange?.(next)
    );
  };

  const style = box
    ? { left: box.x, top: box.y, width: box.w, height: box.h }
    : undefined;

  return (
    <div
      ref={ref}
      className={cn("edit-tray", `edit-tray--${variant}`, {
        "edit-tray--left": enterSide === "left",
        "edit-tray--glide": box?.glide,
        "edit-tray--settled": isSettled,
        "edit-tray--sheet": sheet,
      })}
      style={style}
      role="dialog"
      aria-label={label}
      tabIndex={-1}
      onFocus={onFocus}
      onBlur={onBlur}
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
