import { useId, useLayoutEffect, useRef, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@renderer/components";
import { prefersReducedMotion, widgetEl } from "../canvas/drop-motion";
import { maxScroll, scrollParent } from "../canvas/page-scroll";
import { placeCard } from "./tour-placement";
import type { Tour, TourStep } from "./use-widget-tour";
import "./widget-tour.scss";

const WIDGET_PAD = 4;
const PART_PAD = 6;
const TOP_SPACE = 40;
const BOTTOM_SPACE = 120;
const SCROLL_TOP = 80;

const WIDGET_PARTS: Partial<Record<TourStep, string>> = {
  resize: ".widget-frame__resize",
  edit: ".widget-frame__action",
};

const BAR_PARTS: Partial<Record<TourStep, string>> = {
  color: '[data-tour="highlight"]',
  add: '[data-tour="add"]',
};

const focus = (el: HTMLElement | null | undefined) =>
  el?.focus({ preventScroll: true });

function findTarget(
  step: TourStep,
  widget: HTMLElement | null,
  layer: Element | null
): HTMLElement | null {
  const barPart = BAR_PARTS[step];
  if (barPart) return layer?.querySelector<HTMLElement>(barPart) ?? null;
  const part = WIDGET_PARTS[step];
  return part ? (widget?.querySelector<HTMLElement>(part) ?? null) : widget;
}

function showStep(
  grid: HTMLElement,
  widget: HTMLElement,
  part: HTMLElement,
  area: DOMRect,
  isOpening: boolean
) {
  const hasRoom = widget.offsetHeight <= area.height - TOP_SPACE - BOTTOM_SPACE;
  const { top, bottom } = (hasRoom ? widget : part).getBoundingClientRect();
  if (top >= area.top + TOP_SPACE && bottom <= area.bottom - BOTTOM_SPACE) {
    return;
  }
  const scroller = scrollParent(grid);
  const end = scroller.scrollTop + top - area.top - SCROLL_TOP;
  scroller.scrollTo({
    top: Math.max(0, Math.min(maxScroll(scroller), end)),
    behavior: isOpening || prefersReducedMotion() ? "auto" : "smooth",
  });
}

interface WidgetTourProps {
  tour: Tour;
  gridRef: RefObject<HTMLDivElement | null>;
  onNext: () => void;
  onEnd: () => void;
}

export function WidgetTour({
  tour,
  gridRef,
  onNext,
  onEnd,
}: Readonly<WidgetTourProps>) {
  const { t } = useTranslation("user_profile");
  const titleId = useId();
  const textId = useId();
  const rootRef = useRef<HTMLDivElement>(null);
  const ringRef = useRef<HTMLDivElement>(null);
  const cardRef = useRef<HTMLDivElement>(null);
  const arrowRef = useRef<HTMLElement>(null);
  const nextRef = useRef<HTMLButtonElement>(null);
  const { steps, index, widgetId, isAskedFor } = tour;
  const step = steps[index];
  const isLast = index === steps.length - 1;
  const latest = useRef({ onNext, onEnd, isAskedFor });
  latest.current = { onNext, onEnd, isAskedFor };

  useLayoutEffect(() => {
    focus(nextRef.current);
  }, [step]);

  useLayoutEffect(() => {
    const root = rootRef.current;
    const card = cardRef.current;
    if (!root || !card) return;
    const layer = root.parentElement;

    const onKey = (event: KeyboardEvent) => {
      if (event.defaultPrevented) return;
      if (event.key === "Escape") {
        event.preventDefault();
        latest.current.onEnd();
      } else if (event.key === "Tab") {
        event.preventDefault();
        const buttons = [...card.querySelectorAll<HTMLElement>("button")];
        const at = buttons.indexOf(document.activeElement as HTMLElement);
        const to = at < 0 ? 0 : at + (event.shiftKey ? -1 : 1);
        focus(buttons[(to + buttons.length) % buttons.length]);
      }
    };
    const keepFocus = (event: MouseEvent) => event.preventDefault();
    const bringBack = (event: FocusEvent) => {
      if (!card.contains(event.target as Node)) focus(nextRef.current);
    };

    window.addEventListener("keydown", onKey);
    document.addEventListener("focusin", bringBack);
    root.addEventListener("mousedown", keepFocus);
    return () => {
      window.removeEventListener("keydown", onKey);
      document.removeEventListener("focusin", bringBack);
      root.removeEventListener("mousedown", keepFocus);
      const name = latest.current.isAskedFor ? "tips" : "add";
      focus(layer?.querySelector<HTMLElement>(`[data-tour="${name}"]`));
    };
  }, []);

  useLayoutEffect(() => {
    const root = rootRef.current;
    const ring = ringRef.current;
    const card = cardRef.current;
    const arrow = arrowRef.current;
    const grid = gridRef.current;
    const layer = root?.parentElement;
    if (!root || !layer || !ring || !card || !arrow || !grid) return;
    const widget = widgetId ? widgetEl(grid, widgetId) : null;
    const pad = step === "move" ? WIDGET_PAD : PART_PAD;
    let written = "";
    let frame = 0;

    const place = () => {
      const target = findTarget(step, widget, layer);
      if (!target?.isConnected) {
        latest.current.onNext();
        return;
      }
      frame = requestAnimationFrame(place);
      const area = layer.getBoundingClientRect();
      const page = root.getBoundingClientRect();
      const left = area.left - page.left;
      const top = area.top - page.top;
      const box = target.getBoundingClientRect();
      const around = {
        x: box.left - area.left - pad,
        y: box.top - area.top - pad,
        w: box.width + pad * 2,
        h: box.height + pad * 2,
      };
      const at = placeCard(
        around,
        { w: card.offsetWidth, h: card.offsetHeight },
        { w: area.width, h: area.height }
      );
      const values = JSON.stringify([around, at, left, top]);
      if (values === written) return;
      written = values;
      ring.style.width = `${around.w}px`;
      ring.style.height = `${around.h}px`;
      ring.style.transform = `translate(${(left + around.x).toFixed(1)}px, ${(top + around.y).toFixed(1)}px)`;
      card.style.transform = `translate(${Math.round(left + at.x)}px, ${Math.round(top + at.y)}px)`;
      arrow.style.left = `${at.arrowX}px`;
      arrow.style.top = `${at.arrowY}px`;
      arrow.style.transform = `rotate(${at.arrowTurn}deg)`;
      if (root.dataset.placed === undefined) {
        ring.getBoundingClientRect();
        root.dataset.placed = "";
      }
    };

    const part = findTarget(step, widget, layer);
    if (widget && part && !BAR_PARTS[step]) {
      showStep(
        grid,
        widget,
        part,
        layer.getBoundingClientRect(),
        root.dataset.placed === undefined
      );
    }
    place();
    return () => cancelAnimationFrame(frame);
  }, [step, widgetId, gridRef]);

  return (
    <div ref={rootRef} className="widget-tour">
      <div ref={ringRef} className="widget-tour__ring" />
      <div
        ref={cardRef}
        className="widget-tour__card"
        role="dialog"
        data-hydra-dialog
        aria-modal="true"
        aria-labelledby={titleId}
        aria-describedby={textId}
      >
        <i ref={arrowRef} className="widget-tour__arrow" aria-hidden="true" />
        <div aria-live="polite">
          <h3 id={titleId}>{t(`widgets_tour_${step}_title`)}</h3>
          <p id={textId}>{t(`widgets_tour_${step}_text`)}</p>
        </div>
        <div className="widget-tour__foot">
          <span className="widget-tour__count">
            {t("widgets_tour_step", { step: index + 1, total: steps.length })}
          </span>
          {!isLast && (
            <Button
              theme="outline"
              className="widget-tour__skip"
              onClick={onEnd}
            >
              {t("widgets_tour_skip")}
            </Button>
          )}
          <Button ref={nextRef} onClick={onNext}>
            {t(isLast ? "widgets_tour_done" : "widgets_tour_next")}
          </Button>
        </div>
      </div>
    </div>
  );
}
