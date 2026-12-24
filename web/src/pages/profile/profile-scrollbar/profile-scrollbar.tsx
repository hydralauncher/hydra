import {
  useEffect,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { createPortal } from "react-dom";
import cn from "classnames";
import {
  getScrollbarThumb,
  getScrollDeltaForThumb,
  type ScrollbarThumb,
  type ScrollMetrics,
} from "../../chat-window/chat-scrollbar-math";
import "./profile-scrollbar.scss";

const readMetrics = (): ScrollMetrics => {
  const page = document.documentElement;
  return {
    scrollHeight: page.scrollHeight,
    clientHeight: page.clientHeight,
    scrollFromTop: page.scrollTop,
  };
};

export function ProfileScrollbar() {
  const trackRef = useRef<HTMLDivElement>(null);
  const dragRef = useRef<{ pointerY: number; scrollTop: number } | null>(null);
  const [thumb, setThumb] = useState<ScrollbarThumb | null>(null);
  const [isDragging, setIsDragging] = useState(false);

  useEffect(() => {
    const update = () =>
      setThumb(
        getScrollbarThumb(readMetrics(), trackRef.current?.clientHeight ?? 0)
      );
    const observer = new ResizeObserver(update);
    observer.observe(document.body);
    if (trackRef.current) observer.observe(trackRef.current);
    window.addEventListener("scroll", update, { passive: true });
    update();

    return () => {
      observer.disconnect();
      window.removeEventListener("scroll", update);
    };
  }, []);

  const handlePointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    dragRef.current = {
      pointerY: event.clientY,
      scrollTop: document.documentElement.scrollTop,
    };
    setIsDragging(true);
  };

  const handlePointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (!drag || !trackRef.current) return;
    window.scrollTo({
      top:
        drag.scrollTop +
        getScrollDeltaForThumb(
          event.clientY - drag.pointerY,
          readMetrics(),
          trackRef.current.clientHeight
        ),
      behavior: "instant",
    });
  };

  const endDrag = () => {
    dragRef.current = null;
    setIsDragging(false);
  };

  return createPortal(
    <div ref={trackRef} className="profile-scrollbar" aria-hidden="true">
      {thumb && (
        <div
          className={cn("profile-scrollbar__thumb", {
            "profile-scrollbar__thumb--dragging": isDragging,
          })}
          style={{
            height: thumb.height,
            transform: `translateY(${thumb.top}px)`,
          }}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={endDrag}
          onPointerCancel={endDrag}
          onLostPointerCapture={endDrag}
        />
      )}
    </div>,
    document.body
  );
}
