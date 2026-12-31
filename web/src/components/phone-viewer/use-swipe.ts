import { useEffect, useLayoutEffect, useRef, type RefObject } from "react";
import { useReducedMotion } from "@renderer/hooks/use-reduced-motion";
import { PictureZoom, type Point } from "./picture-zoom";

const AXIS_LOCK_PX = 10;
const AXIS_RATIO = 1.3;
const STEP_PX = 60;
const CLOSE_PX = 110;
const FLICK_MIN_PX = 24;
const FLICK_SPEED = 0.5;
const SAMPLE_WINDOW_MS = 100;
const END_RESISTANCE = 0.3;
const MAX_LAG = 1.9;
const FADE_DISTANCE_PX = 400;
const MIN_BACKDROP_OPACITY = 0.3;
const PAGE_ZOOMED_SCALE = 1.01;
const DOUBLE_TAP_MS = 280;
const DOUBLE_TAP_PX = 40;
const PAN_SLOP_PX = 10;
const TRACK_REST_PX = 1;
const MIN_PINCH_PX = 1;
const SNAP = "280ms cubic-bezier(0.22, 1, 0.36, 1)";

type Axis = "x" | "y";

interface Sample extends Point {
  time: number;
}

interface Gesture {
  pointerId: number;
  start: Sample;
  origin: number;
  axis: Axis | null;
  offset: Record<Axis, number>;
  samples: Sample[];
}

interface SwipeOptions {
  keys: string[];
  index: number;
  aspect: number;
  isLocked: boolean;
  onStep: (step: number) => boolean;
  onClose: () => void;
  onTap: () => void;
  onZoom: (scale: number) => void;
}

const isPageZoomed = () =>
  (window.visualViewport?.scale ?? 1) > PAGE_ZOOMED_SCALE;

const getDistance = (a: Point, b: Point) => Math.hypot(a.x - b.x, a.y - b.y);

const getMiddle = (a: Point, b: Point): Point => ({
  x: (a.x + b.x) / 2,
  y: (a.y + b.y) / 2,
});

const toSample = (event: PointerEvent): Sample => ({
  time: event.timeStamp,
  x: event.clientX,
  y: event.clientY,
});

const getAxis = (x: number, y: number): Axis | null => {
  if (Math.hypot(x, y) < AXIS_LOCK_PX) return null;
  if (Math.abs(x) > Math.abs(y) * AXIS_RATIO) return "x";
  return y > Math.abs(x) * AXIS_RATIO ? "y" : null;
};

const getSpeed = ({ samples }: Gesture, axis: Axis) => {
  const first = samples[0];
  const last = samples.at(-1) ?? first;
  const elapsed = last.time - first.time;
  return elapsed > 0 ? (last[axis] - first[axis]) / elapsed : 0;
};

const isDecisive = (gesture: Gesture, axis: Axis, distance: number) => {
  const moved = gesture.offset[axis];
  const speed = getSpeed(gesture, axis) * Math.sign(moved);
  if (speed < -FLICK_SPEED) return false;
  if (Math.abs(moved) > distance) return true;
  return Math.abs(moved) > FLICK_MIN_PX && speed > FLICK_SPEED;
};

const readTrackOffset = (track: HTMLElement) =>
  new DOMMatrixReadOnly(getComputedStyle(track).transform).m41;

export function useSwipe(
  surfaceRef: RefObject<HTMLElement | null>,
  trackRef: RefObject<HTMLElement | null>,
  backdropRef: RefObject<HTMLElement | null>,
  options: SwipeOptions
) {
  const isReducedMotion = useReducedMotion();
  const latestRef = useRef({ ...options, isReducedMotion });
  latestRef.current = { ...options, isReducedMotion };
  const { keys, index, isLocked } = options;
  const activeKey = keys[index];
  const shownKeyRef = useRef(activeKey);
  const gestureRef = useRef<Gesture | null>(null);
  const zoomRef = useRef<PictureZoom | null>(null);
  const cancelTouchesRef = useRef(() => {});

  const placeRef = useRef((x: number, y: number, isAnimated: boolean) => {
    const track = trackRef.current;
    const backdrop = backdropRef.current;
    if (!track || !backdrop) return;
    const isMoving = isAnimated && !latestRef.current.isReducedMotion;
    track.style.transition = isMoving ? `transform ${SNAP}` : "none";
    track.style.transform = `translate3d(${x}px, ${y}px, 0)`;
    backdrop.style.transition = isMoving ? `opacity ${SNAP}` : "none";
    backdrop.style.opacity = String(
      Math.max(MIN_BACKDROP_OPACITY, 1 - y / FADE_DISTANCE_PX)
    );
  });

  useLayoutEffect(() => {
    const step = index - keys.indexOf(shownKeyRef.current);
    const wasListed = keys.includes(shownKeyRef.current);
    const isSame = shownKeyRef.current === activeKey;
    shownKeyRef.current = activeKey;
    const track = trackRef.current;
    if (isSame || !track) return;

    gestureRef.current = null;
    cancelTouchesRef.current();
    zoomRef.current?.reset(false);
    const place = placeRef.current;
    if (!wasListed || Math.abs(step) !== 1) {
      place(0, 0, false);
      return;
    }
    const width = track.clientWidth;
    const limit = width * MAX_LAG;
    const offset = readTrackOffset(track) + step * width;
    place(Math.min(limit, Math.max(-limit, offset)), 0, false);
    track.getBoundingClientRect();
    place(0, 0, true);
  }, [activeKey, index, keys, trackRef]);

  useEffect(() => {
    if (!isLocked) return;
    cancelTouchesRef.current();
    zoomRef.current?.reset(true);
    if (!gestureRef.current) return;
    gestureRef.current = null;
    placeRef.current(0, 0, true);
  }, [isLocked]);

  useEffect(() => {
    const surface = surfaceRef.current;
    const track = trackRef.current;
    if (!surface || !track) return;

    const place = placeRef.current;
    const zoom = new PictureZoom(
      surface,
      () => latestRef.current.aspect,
      (scale) => latestRef.current.onZoom(scale)
    );
    zoomRef.current = zoom;
    const pointers = new Map<number, Sample>();
    let pressed: Sample | null = null;
    let hasMoved = false;
    let isPinching = false;
    let lastTap: Sample | null = null;
    let tapTimeout: ReturnType<typeof setTimeout> | undefined;
    let hasLastTapRun = false;

    cancelTouchesRef.current = () => {
      pointers.clear();
      isPinching = false;
      lastTap = null;
      clearTimeout(tapTimeout);
    };

    const settle = () => {
      gestureRef.current = null;
      place(0, 0, true);
    };

    const onPointerDown = (event: PointerEvent) => {
      const start = toSample(event);
      pointers.set(event.pointerId, start);
      pressed = start;
      hasMoved = pointers.size > 1;
      const isBlocked = latestRef.current.isLocked || isPageZoomed();
      if (hasMoved) {
        if (gestureRef.current) settle();
        isPinching = !isBlocked && pointers.size === 2 && zoom.start();
        return;
      }
      if (event.button !== 0 || isBlocked || zoom.isZoomed) return;

      const origin = readTrackOffset(track);
      hasMoved = Math.abs(origin) > TRACK_REST_PX;
      if (hasMoved) place(origin, 0, false);
      gestureRef.current = {
        pointerId: event.pointerId,
        start,
        origin,
        axis: null,
        offset: { x: origin, y: 0 },
        samples: [start],
      };
    };

    const lockAxis = (gesture: Gesture, sample: Sample) => {
      gesture.axis = getAxis(
        sample.x - gesture.start.x,
        sample.y - gesture.start.y
      );
      if (!gesture.axis) return;
      hasMoved = true;
      gesture.start = sample;
      surface.setPointerCapture(gesture.pointerId);
    };

    const drag = (gesture: Gesture, sample: Sample) => {
      if (gesture.axis === "y") {
        gesture.offset.y = Math.max(0, sample.y - gesture.start.y);
        place(gesture.origin, gesture.offset.y, false);
        return;
      }
      const { keys: list, index: position } = latestRef.current;
      const x = gesture.origin + sample.x - gesture.start.x;
      const isPastEnd = x > 0 ? position === 0 : position === list.length - 1;
      gesture.offset.x = x;
      place(isPastEnd ? x * END_RESISTANCE : x, 0, false);
    };

    const moveZoomed = (previous: Sample, sample: Sample) => {
      if (pointers.size > 1) {
        if (!isPinching) return;
        const other = [...pointers.values()].find((point) => point !== sample);
        if (!other) return;
        zoom.move(
          getMiddle(previous, other),
          getMiddle(sample, other),
          getDistance(sample, other) /
            Math.max(MIN_PINCH_PX, getDistance(previous, other))
        );
        return;
      }
      if (pressed && getDistance(pressed, sample) > PAN_SLOP_PX) {
        hasMoved = true;
      }
      zoom.move(previous, sample, 1);
    };

    const onPointerMove = (event: PointerEvent) => {
      const previous = pointers.get(event.pointerId);
      if (!previous) return;
      const sample = toSample(event);
      pointers.set(event.pointerId, sample);
      if (latestRef.current.isLocked) return;
      if (pointers.size > 1 || zoom.isZoomed) {
        moveZoomed(previous, sample);
        return;
      }
      const gesture = gestureRef.current;
      if (gesture?.pointerId !== event.pointerId) return;
      gesture.samples = [
        ...gesture.samples.filter(
          ({ time }) => sample.time - time < SAMPLE_WINDOW_MS
        ),
        sample,
      ];
      if (!gesture.axis) lockAxis(gesture, sample);
      if (gesture.axis) drag(gesture, sample);
    };

    const release = (event: PointerEvent) => {
      pointers.delete(event.pointerId);
      if (!isPinching || pointers.size > 1) return;
      isPinching = false;
      zoom.finish();
    };

    const onPointerUp = (event: PointerEvent) => {
      const gesture = gestureRef.current;
      if (gesture?.pointerId !== event.pointerId) return;
      gesture.samples.push(toSample(event));

      if (gesture.axis === "y" && isDecisive(gesture, "y", CLOSE_PX)) {
        gestureRef.current = null;
        latestRef.current.onClose();
        return;
      }
      const step = gesture.offset.x < 0 ? 1 : -1;
      const isStep =
        gesture.axis === "x" &&
        isDecisive(gesture, "x", STEP_PX) &&
        latestRef.current.onStep(step);
      gestureRef.current = null;
      if (!isStep) settle();
    };

    const onPointerCancel = (event: PointerEvent) => {
      hasMoved = true;
      if (gestureRef.current?.pointerId === event.pointerId) settle();
    };

    const tap = (sample: Sample) => {
      clearTimeout(tapTimeout);
      const isDoubleTap =
        lastTap !== null &&
        sample.time - lastTap.time < DOUBLE_TAP_MS &&
        getDistance(sample, lastTap) < DOUBLE_TAP_PX;
      if (isDoubleTap && zoom.start()) {
        lastTap = null;
        if (hasLastTapRun) latestRef.current.onTap();
        zoom.toggle(sample, !latestRef.current.isReducedMotion);
        return;
      }
      lastTap = sample;
      hasLastTapRun = false;
      tapTimeout = setTimeout(() => {
        hasLastTapRun = true;
        latestRef.current.onTap();
      }, DOUBLE_TAP_MS);
    };

    const onClick = (event: MouseEvent) => {
      if (hasMoved && event.detail > 0) {
        event.preventDefault();
        event.stopPropagation();
        return;
      }
      const isControl =
        event.target instanceof Element &&
        event.target.closest("a, button") !== null;
      if (isControl || latestRef.current.isLocked) return;
      tap({ time: event.timeStamp, x: event.clientX, y: event.clientY });
    };

    const onPageZoom = () => {
      surface.toggleAttribute("data-page-zoomed", isPageZoomed());
    };

    const onResize = () => zoom.reset(false);
    onPageZoom();

    surface.addEventListener("pointerdown", onPointerDown);
    surface.addEventListener("pointermove", onPointerMove);
    surface.addEventListener("pointerup", onPointerUp);
    surface.addEventListener("pointercancel", onPointerCancel);
    surface.addEventListener("click", onClick, true);
    window.addEventListener("pointerup", release, true);
    window.addEventListener("pointercancel", release, true);
    window.addEventListener("resize", onResize);
    window.visualViewport?.addEventListener("resize", onPageZoom);
    return () => {
      clearTimeout(tapTimeout);
      surface.removeEventListener("pointerdown", onPointerDown);
      surface.removeEventListener("pointermove", onPointerMove);
      surface.removeEventListener("pointerup", onPointerUp);
      surface.removeEventListener("pointercancel", onPointerCancel);
      surface.removeEventListener("click", onClick, true);
      window.removeEventListener("pointerup", release, true);
      window.removeEventListener("pointercancel", release, true);
      window.removeEventListener("resize", onResize);
      window.visualViewport?.removeEventListener("resize", onPageZoom);
    };
  }, [surfaceRef, trackRef]);
}
