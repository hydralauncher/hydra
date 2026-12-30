import { useEffect, useEffectEvent, useRef } from "react";
import { useScrollLock } from "@renderer/components/backdrop/use-scroll-lock";
import { followKeyboard, followSwipe } from "./sheet-gestures";

interface TabMenuSheetHeaderProps {
  title: string;
  onClose: () => void;
}

export function TabMenuSheetHeader({
  title,
  onClose,
}: Readonly<TabMenuSheetHeaderProps>) {
  const headerRef = useRef<HTMLDivElement>(null);
  const close = useEffectEvent(onClose);
  useScrollLock();

  useEffect(() => {
    const header = headerRef.current;
    const sheet = header?.closest<HTMLElement>("[role=menu]");
    if (!header || !sheet) return undefined;
    const events = new AbortController();
    followKeyboard(sheet, events.signal);
    followSwipe(sheet, header, () => close(), events.signal);
    return () => events.abort();
  }, []);

  return (
    <div ref={headerRef} className="showcase-menu__title">
      {title}
    </div>
  );
}
