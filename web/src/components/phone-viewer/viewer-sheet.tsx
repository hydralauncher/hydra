import { useEffect, useRef, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";

interface ViewerSheetProps {
  kind: "options" | "comments";
  label: string;
  isOpen?: boolean;
  onClose: () => void;
  children: ReactNode;
}

export function ViewerSheet({
  kind,
  label,
  isOpen = true,
  onClose,
  children,
}: Readonly<ViewerSheetProps>) {
  const { t } = useTranslation("screenshots");
  const sheetRef = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    if (!isOpen) return;
    const previouslyFocused = document.activeElement;
    sheetRef.current?.focus({ preventScroll: true });
    return () => {
      if (previouslyFocused instanceof HTMLElement) {
        previouslyFocused.focus({ preventScroll: true });
      }
    };
  }, [isOpen]);

  return (
    <dialog
      ref={sheetRef}
      className={cn("phone-viewer__sheet", `phone-viewer__sheet--${kind}`)}
      open={isOpen}
      aria-modal="true"
      aria-label={label}
      tabIndex={-1}
      hidden={!isOpen}
      inert={!isOpen}
      data-viewer-sheet
    >
      <button
        type="button"
        className="phone-viewer__handle"
        aria-label={t("close")}
        onClick={onClose}
      />
      {children}
    </dialog>
  );
}
