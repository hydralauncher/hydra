import { useEffect, useRef, useState, type ReactNode } from "react";
import cn from "classnames";

interface ProfileDialogScrollProps {
  className?: string;
  isBusy?: boolean;
  children: ReactNode;
}

export function ProfileDialogScroll({
  className,
  isBusy,
  children,
}: Readonly<ProfileDialogScrollProps>) {
  const scrollRef = useRef<HTMLDivElement>(null);
  const endRef = useRef<HTMLDivElement>(null);
  const [hasMore, setHasMore] = useState(false);

  useEffect(() => {
    if (!endRef.current) return;
    const observer = new IntersectionObserver(
      ([entry]) => setHasMore(!entry.isIntersecting),
      { root: scrollRef.current }
    );
    observer.observe(endRef.current);
    return () => observer.disconnect();
  }, []);

  return (
    <div
      className={cn("profile-dialog__view", {
        "profile-dialog__view--more": hasMore,
      })}
    >
      <div
        ref={scrollRef}
        className={cn("profile-dialog__scroll", className)}
        aria-busy={isBusy}
      >
        {children}
        <div ref={endRef} className="profile-dialog__end" aria-hidden="true" />
      </div>
    </div>
  );
}
