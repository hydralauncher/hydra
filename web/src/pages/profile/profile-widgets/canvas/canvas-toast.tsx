import { useTranslation } from "react-i18next";

export interface ToastState {
  id: number;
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
  return (
    <div className="canvas-toast" role="status" key={toast.id}>
      <span>{toast.text}</span>
      {toast.undo && canUndo ? (
        <button type="button" onClick={onUndo}>
          {t("widgets_undo")}
        </button>
      ) : (
        <span className="canvas-toast__spacer" />
      )}
    </div>
  );
}
