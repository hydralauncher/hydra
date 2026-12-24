import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { ReactNode } from "react";
import cn from "classnames";

interface CollapseProps {
  id: string;
  open: boolean;
  animated: boolean;
  children: ReactNode;
}

export function Collapse({
  id,
  open,
  animated,
  children,
}: Readonly<CollapseProps>) {
  const ref = useRef<HTMLDivElement>(null);
  const [mounted, setMounted] = useState(open);
  const [entered, setEntered] = useState(open);
  const [settled, setSettled] = useState(open);

  if (open && !mounted) setMounted(true);
  if (!open && !animated && mounted) setMounted(false);
  if (!open && settled) setSettled(false);

  const rendered = animated ? mounted : open;
  const expanded = open && (!animated || entered);

  useLayoutEffect(() => {
    ref.current?.getBoundingClientRect();
    setEntered(mounted);
  }, [mounted]);

  useLayoutEffect(() => {
    if (ref.current) ref.current.inert = !open;
  }, [open, rendered]);

  useEffect(() => {
    if (!animated) return;
    let stale = false;
    const running = ref.current?.getAnimations() ?? [];
    void Promise.allSettled(
      running.map((animation) => animation.finished)
    ).then(() => {
      if (stale) return;
      setSettled(expanded);
      if (!open) setMounted(false);
    });
    return () => {
      stale = true;
    };
  }, [animated, open, expanded]);

  if (!rendered) return null;

  return (
    <div
      ref={ref}
      id={id}
      className={cn("widgets-collapse", {
        "widgets-collapse--open": expanded,
        "widgets-collapse--settled": !animated || (expanded && settled),
        "widgets-collapse--instant": !animated,
      })}
    >
      <div className="widgets-collapse__clip">{children}</div>
    </div>
  );
}
