import { useTranslation } from "react-i18next";

export interface ToastState {
  id: number;
  text: string;
  undo: boolean;
  problem?: "error" | "conflict";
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
  let action: { label: string; run: () => void } | null = null;
  if (toast.undo && canUndo) {
    action = { label: t("widgets_undo"), run: onUndo };
  } else if (toast.problem === "conflict") {
    action = { label: t("reload"), run: () => window.location.reload() };
  }

  return (
    <div
      className="canvas-toast"
      role={toast.problem ? "alert" : "status"}
      key={toast.id}
    >
      <span>{toast.text}</span>
      {action ? (
        <button type="button" onClick={action.run}>
          {action.label}
        </button>
      ) : (
        <span className="canvas-toast__spacer" />
      )}
    </div>
  );
}
