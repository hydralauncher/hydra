import "./backdrop.scss";
import cn from "classnames";

import { bridge } from "@renderer/platform";
import { useScrollLock } from "./use-scroll-lock";

export interface BackdropProps {
  isClosing?: boolean;
  className?: string;
  children: React.ReactNode;
}

export function Backdrop({
  isClosing = false,
  className,
  children,
}: Readonly<BackdropProps>) {
  useScrollLock();

  return (
    <div
      className={cn("backdrop", className, {
        "backdrop--closing": isClosing,
        "backdrop--windows": bridge.platform === "win32",
      })}
    >
      {children}
    </div>
  );
}
