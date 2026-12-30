import type { ReactNode } from "react";
import cn from "classnames";
import { useProfileBackground } from "../profile-edit/profile-draft";
import "./profile-body.scss";

interface ProfileBodyProps {
  canShowPanel: boolean;
  children: ReactNode;
}

export function ProfileBody({
  canShowPanel,
  children,
}: Readonly<ProfileBodyProps>) {
  const { mode, settings } = useProfileBackground();
  const hasPanel = settings.hasPanel && canShowPanel;

  return (
    <div
      className={cn("profile-body", {
        "profile-body--full-page": mode === "PAGE",
        "profile-body--panel": hasPanel,
      })}
    >
      {children}
    </div>
  );
}
