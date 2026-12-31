import {
  useEffect,
  useLayoutEffect,
  useRef,
  useSyncExternalStore,
} from "react";
import { createPortal } from "react-dom";
import {
  getTip,
  hideTip,
  placeTip,
  setTipElement,
  subscribeTip,
} from "./cursor-tip-store";
import { TipBody } from "./tip-body";
import { startTitleTips } from "./title-tips";
import "./cursor-tip.scss";

export function CursorTip() {
  const content = useSyncExternalStore(subscribeTip, getTip);
  const ref = useRef<HTMLDivElement>(null);

  useLayoutEffect(() => {
    const element = ref.current;
    setTipElement(element);
    if (!element) return undefined;
    const observer = new ResizeObserver(placeTip);
    observer.observe(element);
    return () => {
      observer.disconnect();
      setTipElement(null);
    };
  }, [content]);

  useEffect(() => hideTip, []);
  useEffect(startTitleTips, []);

  if (!content) return null;

  return createPortal(
    <div
      ref={ref}
      className="cursor-tip"
      role="tooltip"
      style={
        "highlight" in content
          ? ({ "--pw-highlight": content.highlight } as React.CSSProperties)
          : undefined
      }
    >
      <TipBody content={content} />
    </div>,
    document.body
  );
}
