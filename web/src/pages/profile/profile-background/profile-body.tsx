import {
  useLayoutEffect,
  useRef,
  useState,
  type AnimationEvent,
  type ReactNode,
} from "react";
import cn from "classnames";
import { useProfileBackground } from "../profile-edit/profile-draft";
import "./profile-body.scss";

const REACH_MARGIN_PX = 32;

interface ProfileBodyProps {
  isOverview: boolean;
  children: ReactNode;
}

export function ProfileBody({
  isOverview,
  children,
}: Readonly<ProfileBodyProps>) {
  const { mode, settings } = useProfileBackground();
  const ref = useRef<HTMLDivElement>(null);
  const isFullPage = mode === "PAGE";
  const isOpen = settings.hasPanel || (isFullPage && !isOverview);
  const [wasOpen, setWasOpen] = useState(isOpen);
  const [isMoving, setIsMoving] = useState(false);

  if (wasOpen !== isOpen) {
    setWasOpen(isOpen);
    setIsMoving(true);
  }

  useLayoutEffect(() => {
    const body = ref.current;
    if (!body || !isMoving) return;
    const reach = window.innerHeight - body.getBoundingClientRect().top;
    body.style.setProperty("--reach", `${reach + REACH_MARGIN_PX}px`);
  }, [isMoving, isOpen]);

  const handleAnimationEnd = (event: AnimationEvent<HTMLDivElement>) => {
    if (event.target === ref.current) setIsMoving(false);
  };

  return (
    <div
      ref={ref}
      className={cn("profile-body", {
        "profile-body--full-page": isFullPage,
        "profile-body--panel": settings.hasPanel,
        "profile-body--open": isOpen,
        "profile-body--opening": isMoving && isOpen,
        "profile-body--closing": isMoving && !isOpen,
      })}
      onAnimationEnd={handleAnimationEnd}
    >
      {children}
    </div>
  );
}
