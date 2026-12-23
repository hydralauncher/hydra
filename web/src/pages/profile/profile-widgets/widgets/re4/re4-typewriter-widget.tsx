import { useEffect, useMemo, useRef, useState } from "react";
import type { WidgetProps } from "../widget-props";
import { newestSave, readRe4Saves } from "./re4-data";
import { readRe4Screen, type Re4Screen } from "./re4-settings-model";
import type { Re4Save } from "./re4-types";
import { Re4Widget, type Re4View } from "./re4-widget";
import {
  rowBoxes,
  SELECTED_ROW,
  slotAt,
  SLOTS,
  TypewriterScreen,
} from "./typewriter-screen";

const VISIBLE_THRESHOLD = 0.5;
const WHEEL_NOTCH = 50;
const WHEEL_IDLE_MS = 250;
const WHEEL_LINE_PX = 33;
const WHEEL_PAGE_PX = 400;

const wheelPixels = (event: WheelEvent) => {
  if (event.deltaMode === WheelEvent.DOM_DELTA_LINE) {
    return event.deltaY * WHEEL_LINE_PX;
  }
  if (event.deltaMode === WheelEvent.DOM_DELTA_PAGE) {
    return event.deltaY * WHEEL_PAGE_PX;
  }
  return event.deltaY;
};

function TypewriterCard({
  view,
  mode,
}: Readonly<{ view: Re4View; mode: Re4Screen }>) {
  const { art, box, text } = view;
  const { t } = text;
  const saves = useMemo(() => readRe4Saves(view.data.saves), [view.data]);
  const bySlot = useMemo(
    () => new Map(saves.map((save) => [save.slot - 1, save])),
    [saves]
  );
  const [cursor, setCursor] = useState(
    () => (newestSave(saves)?.slot ?? 1) - 1
  );
  const [hasMoved, setHasMoved] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const selectedRef = useRef<HTMLButtonElement>(null);
  const screenRef = useRef<TypewriterScreen | null>(null);
  const start = useRef(cursor);
  const base = art("typewriter");

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const screen = new TypewriterScreen({
      canvas,
      textureUrl: (index) => `${base}/${index}.webp`,
      cursor: start.current,
      onCursor: (next) => {
        start.current = next;
        setCursor(next);
        setHasMoved(true);
      },
    });
    screenRef.current = screen;
    const observer = new IntersectionObserver(
      (entries) => {
        const last = entries[entries.length - 1];
        screen.setVisible(last.isIntersecting);
      },
      { threshold: VISIBLE_THRESHOLD }
    );
    observer.observe(canvas);
    return () => {
      observer.disconnect();
      screen.dispose();
      screenRef.current = null;
    };
  }, [base]);

  useEffect(() => screenRef.current?.setSaves(saves), [saves, base]);
  useEffect(() => screenRef.current?.setMode(mode), [mode, base]);
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const zoom = canvas.getBoundingClientRect().width / box.w || 1;
    screenRef.current?.resize(box.w, box.h, Math.max(1, zoom));
  }, [box.w, box.h, base]);

  // The page scrolls past the widget until the reader focuses the list.
  useEffect(() => {
    const root = rootRef.current;
    if (!root) return;
    let travelled = 0;
    let movedAt = 0;
    const handleWheel = (event: WheelEvent) => {
      if (event.ctrlKey || !root.contains(document.activeElement)) return;
      event.preventDefault();
      const delta = wheelPixels(event);
      const now = performance.now();
      const isNewGesture =
        now - movedAt > WHEEL_IDLE_MS ||
        Math.sign(delta) !== Math.sign(travelled);
      travelled = isNewGesture ? delta : travelled + delta;
      movedAt = now;
      if (Math.abs(travelled) < WHEEL_NOTCH) return;
      screenRef.current?.move(Math.sign(travelled));
      travelled = 0;
    };
    root.addEventListener("wheel", handleWheel, { passive: false });
    return () => root.removeEventListener("wheel", handleWheel);
  }, []);

  const describe = (slot: number) => {
    const save: Re4Save | undefined = bySlot.get(slot);
    return save
      ? t("widget_re4_type_row", {
          slot: slot + 1,
          save: text.saveSummary(save),
        })
      : t("widget_re4_type_row_empty", { slot: slot + 1 });
  };

  return (
    <div
      ref={rootRef}
      className="re4-type"
      role="group"
      aria-label={t("widget_re4_type_summary", {
        count: saves.length,
        total: SLOTS,
      })}
      onKeyDown={(event) => {
        if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
        event.preventDefault();
        event.stopPropagation();
        screenRef.current?.move(event.key === "ArrowDown" ? 1 : -1);
        selectedRef.current?.focus({ preventScroll: true });
      }}
    >
      <canvas ref={canvasRef} aria-hidden />
      {rowBoxes(box.w, box.h).map(({ row, ...rect }) => {
        const isSelected = row === SELECTED_ROW;
        return (
          <button
            key={row}
            ref={isSelected ? selectedRef : undefined}
            type="button"
            className="re4-type__row"
            tabIndex={isSelected ? 0 : -1}
            aria-current={isSelected}
            aria-label={describe(slotAt(cursor, row))}
            style={rect}
            onClick={() => {
              screenRef.current?.move(row - SELECTED_ROW);
              selectedRef.current?.focus({ preventScroll: true });
            }}
          />
        );
      })}
      <span className="re4-type__live" aria-live="polite">
        {hasMoved ? describe(cursor) : ""}
      </span>
    </div>
  );
}

export function Re4TypewriterWidget(props: Readonly<WidgetProps>) {
  const mode = readRe4Screen(props.settings);
  return (
    <Re4Widget
      {...props}
      type="g_re4_type"
      render={(view) => <TypewriterCard view={view} mode={mode} />}
    />
  );
}
