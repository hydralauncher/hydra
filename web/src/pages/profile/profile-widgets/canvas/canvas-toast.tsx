import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";

export interface ToastState {
  text: string;
  undo: boolean;
}

interface CanvasToastProps {
  toast: ToastState;
  canUndo: boolean;
  onUndo: () => void;
}

export function CanvasToast({
  toast,
  canUndo,
  onUndo,
}: Readonly<CanvasToastProps>) {
  const { t } = useTranslation("user_profile");
  return createPortal(
    <div className="canvas-toast" role="status">
      <span>{toast.text}</span>
      {canUndo ? (
        <button type="button" onClick={onUndo}>
          {t("widgets_undo")}
        </button>
      ) : (
        <span className="canvas-toast__spacer" />
      )}
    </div>,
    document.body
  );
}
