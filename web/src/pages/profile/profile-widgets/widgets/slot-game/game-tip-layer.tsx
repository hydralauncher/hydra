import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type FocusEvent,
  type PointerEvent,
  type RefObject,
} from "react";
import { createPortal } from "react-dom";

const VIEWPORT_MARGIN_PX = 8;
const HOST_GAP_PX = 10;

interface ActiveTip {
  host: HTMLElement;
  html: string;
  className: string;
}

function readTip(host: HTMLElement, tipClass: string): ActiveTip | null {
  const source = host.querySelector<HTMLElement>(`:scope > .${tipClass}`);
  return source
    ? { host, html: source.innerHTML, className: source.className }
    : null;
}

function placeTip(tip: HTMLElement, host: HTMLElement) {
  const margin = VIEWPORT_MARGIN_PX;
  const viewWidth = document.documentElement.clientWidth;
  const viewHeight = window.innerHeight;
  tip.style.maxWidth = `${viewWidth - margin * 2}px`;
  const hostRect = host.getBoundingClientRect();
  const width = tip.offsetWidth;
  const height = tip.offsetHeight;
  const above = hostRect.top - HOST_GAP_PX - height;
  const below = hostRect.bottom + HOST_GAP_PX;
  let top = above;
  if (above < margin) {
    const roomAbove = hostRect.top - margin;
    const roomBelow = viewHeight - margin - hostRect.bottom;
    top =
      below + height <= viewHeight - margin || roomBelow > roomAbove
        ? below
        : above;
  }
  top = Math.min(Math.max(top, margin), viewHeight - margin - height);
  top = Math.max(top, margin);
  let left = hostRect.left + hostRect.width / 2 - width / 2;
  left = Math.min(Math.max(left, margin), viewWidth - margin - width);
  left = Math.max(left, margin);
  tip.style.left = `${left}px`;
  tip.style.top = `${top}px`;
  tip.style.visibility = "visible";
}

export interface TipClasses {
  host: string;
  tip: string;
  layer: string;
}

export function useGameTip(
  rootRef: RefObject<HTMLElement | null>,
  isEditing: boolean,
  classes: TipClasses
) {
  const [tip, setTip] = useState<ActiveTip | null>(null);
  const tipRef = useRef<HTMLSpanElement>(null);
  const pointerRef = useRef("mouse");

  const open = useCallback(
    (target: EventTarget | null) => {
      const root = rootRef.current;
      if (isEditing || !root || !(target instanceof Element)) return;
      const host = target.closest<HTMLElement>(`.${classes.host}`);
      if (!host || !root.contains(host)) return;
      const next = readTip(host, classes.tip);
      if (!next) return;
      setTip((current) => (current?.host === host ? current : next));
    },
    [isEditing, rootRef, classes.host, classes.tip]
  );

  const close = useCallback(() => setTip(null), []);

  useEffect(() => {
    if (isEditing) setTip(null);
  }, [isEditing]);

  useLayoutEffect(() => {
    if (tip && tipRef.current) placeTip(tipRef.current, tip.host);
  }, [tip]);

  const tipHost = tip?.host;
  useEffect(() => {
    if (!tipHost) return;
    const observer = new MutationObserver(() => {
      const next = readTip(tipHost, classes.tip);
      setTip((current) => {
        if (current?.host !== tipHost) return current;
        const unchanged =
          current.html === next?.html && current.className === next.className;
        return unchanged ? current : next;
      });
    });
    observer.observe(tipHost, {
      attributes: true,
      characterData: true,
      childList: true,
      subtree: true,
    });
    return () => observer.disconnect();
  }, [tipHost, classes.tip]);

  useEffect(() => {
    if (!tip) return;
    const onDown = (event: globalThis.PointerEvent) => {
      if (!(event.target instanceof Node) || !tip.host.contains(event.target)) {
        setTip(null);
      }
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setTip(null);
    };
    window.addEventListener("scroll", close, true);
    window.addEventListener("resize", close);
    document.addEventListener("pointerdown", onDown, true);
    document.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("scroll", close, true);
      window.removeEventListener("resize", close);
      document.removeEventListener("pointerdown", onDown, true);
      document.removeEventListener("keydown", onKey);
    };
  }, [tip, close]);

  const handlers = {
    onPointerDown: (event: PointerEvent) => {
      pointerRef.current = event.pointerType;
      if (event.pointerType !== "mouse") open(event.target);
    },
    onPointerOver: (event: PointerEvent) => {
      if (event.pointerType === "mouse") open(event.target);
    },
    onPointerOut: (event: PointerEvent) => {
      if (event.pointerType !== "mouse" || !tip) return;
      const next = event.relatedTarget;
      if (!(next instanceof Node) || !tip.host.contains(next)) setTip(null);
    },
    onFocus: (event: FocusEvent) => {
      const keyboard =
        event.target instanceof Element &&
        event.target.matches(":focus-visible");
      if (keyboard || pointerRef.current === "mouse") open(event.target);
    },
    onBlur: (event: FocusEvent) => {
      const next = event.relatedTarget;
      if (tip && (!(next instanceof Node) || !tip.host.contains(next))) {
        setTip(null);
      }
    },
  };

  const layer = tip
    ? createPortal(
        <div className={classes.layer} role="tooltip">
          <span
            ref={tipRef}
            className={tip.className}
            dangerouslySetInnerHTML={{ __html: tip.html }}
          />
        </div>,
        document.body
      )
    : null;

  return { handlers, layer };
}
