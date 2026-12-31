import type { ReactNode } from "react";
import cn from "classnames";
import { useProfileBackground } from "../profile-edit/profile-draft";

export function ProfileBody({ children }: Readonly<{ children: ReactNode }>) {
  const { mode } = useProfileBackground();

  return (
    <div
      className={cn("profile-body", {
        "profile-body--full-page": mode === "PAGE",
      })}
    >
      {children}
    </div>
  );
}
