import type { ReactNode } from "react";
import { createPortal } from "react-dom";
import { usePageArea } from "./use-page-area";
import "./edit-layer.scss";

export function EditLayer({ children }: Readonly<{ children: ReactNode }>) {
  usePageArea(true);
  return createPortal(
    <div className="edit-layer">{children}</div>,
    document.body
  );
}
