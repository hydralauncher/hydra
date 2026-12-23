import type { ReactNode, Ref } from "react";
import { createPortal } from "react-dom";
import { usePageArea } from "./use-page-area";
import "./edit-layer.scss";

interface EditLayerProps {
  ref: Ref<HTMLDivElement>;
  children: ReactNode;
}

export function EditLayer({ ref, children }: Readonly<EditLayerProps>) {
  usePageArea(true);
  return createPortal(
    <div className="edit-layer" ref={ref}>
      {children}
    </div>,
    document.body
  );
}
