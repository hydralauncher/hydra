import { useCallback } from "react";
import { useAppDispatch } from "./redux";
import { showToast } from "@renderer/features";

const CONFLICT_TOAST_DURATION = 15000;

export function useToast() {
  const dispatch = useAppDispatch();

  const showSuccessToast = useCallback(
    (title: string, message?: string, duration?: number) => {
      dispatch(
        showToast({
          title,
          message,
          type: "success",
          duration,
        })
      );
    },
    [dispatch]
  );

  const showErrorToast = useCallback(
    (title: string, message?: string, duration?: number) => {
      dispatch(
        showToast({
          title,
          message,
          type: "error",
          duration,
        })
      );
    },
    [dispatch]
  );

  const showWarningToast = useCallback(
    (title: string, message?: string, duration?: number) => {
      dispatch(
        showToast({
          title,
          message,
          type: "warning",
          duration,
        })
      );
    },
    [dispatch]
  );

  const showConflictToast = useCallback(
    (title: string, actionLabel: string) => {
      dispatch(
        showToast({
          title,
          type: "warning",
          duration: CONFLICT_TOAST_DURATION,
          action: { label: actionLabel, kind: "reload" },
        })
      );
    },
    [dispatch]
  );

  return {
    showSuccessToast,
    showErrorToast,
    showWarningToast,
    showConflictToast,
  };
}
