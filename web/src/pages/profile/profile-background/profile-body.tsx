import type { ReactNode } from "react";
import cn from "classnames";
import { useProfileBackground } from "../profile-edit/profile-draft";
import "./profile-body.scss";

interface ProfileBodyProps {
  children: ReactNode;
}

export function ProfileBody({ children }: Readonly<ProfileBodyProps>) {
  const { mode, settings } = useProfileBackground();

  return (
    <div
      className={cn("profile-body", {
        "profile-body--full-page": mode === "PAGE",
        "profile-body--panel": settings.hasPanel,
      })}
    >
      {children}
    </div>
  );
}
