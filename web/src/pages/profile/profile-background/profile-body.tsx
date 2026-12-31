import { useState, type ReactNode } from "react";
import cn from "classnames";
import { useProfileBackground } from "../profile-edit/profile-draft";
import "./profile-body.scss";

interface ProfileBodyProps {
  isOverview: boolean;
  children: ReactNode;
}

export function ProfileBody({
  isOverview,
  children,
}: Readonly<ProfileBodyProps>) {
  const { mode, settings } = useProfileBackground();
  const [startedOnOverview] = useState(isOverview);
  const [hasSwitched, setHasSwitched] = useState(false);
  const isFullPage = mode === "PAGE";
  const isAutoPanel = isFullPage && !settings.hasPanel && !isOverview;
  const canSlide = isFullPage && !settings.hasPanel && hasSwitched;

  if (!hasSwitched && isOverview !== startedOnOverview) setHasSwitched(true);

  return (
    <div
      className={cn("profile-body", {
        "profile-body--full-page": isFullPage,
        "profile-body--panel": settings.hasPanel || isAutoPanel,
        "profile-body--slide-down": canSlide && !isOverview,
        "profile-body--slide-up": canSlide && isOverview,
      })}
    >
      {children}
    </div>
  );
}
