import {
  useEffect,
  useId,
  useRef,
  type ReactNode,
  type RefObject,
} from "react";
import cn from "classnames";
import { Modal } from "@renderer/components";
import { useFocusTrap } from "@renderer/hooks/use-focus-trap";
import "./profile-dialog.scss";

interface ProfileDialogProps {
  title: string;
  detail?: string;
  className?: string;
  initialFocusRef?: RefObject<HTMLElement | null>;
  onClose: () => void;
  children: ReactNode;
}

export function ProfileDialog({
  title,
  detail,
  className,
  initialFocusRef,
  onClose,
  children,
}: Readonly<ProfileDialogProps>) {
  const titleId = useId();
  const dialogRef = useRef<HTMLElement | null>(null);

  useFocusTrap(dialogRef, true);
  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    dialog.setAttribute("aria-labelledby", titleId);
    dialog.tabIndex = -1;
    (initialFocusRef?.current ?? dialog).focus();
  }, [initialFocusRef, titleId]);

  return (
    <Modal
      visible
      className={cn("profile-dialog", className)}
      backdropClassName="profile-dialog-backdrop"
      noContentPadding
      onClose={onClose}
      title={
        <>
          <span id={titleId}>{title}</span>
          {detail && <em className="profile-dialog__detail">{detail}</em>}
        </>
      }
    >
      <div
        className="profile-dialog__body"
        ref={(element) => {
          dialogRef.current =
            element?.closest<HTMLElement>("[role=dialog]") ?? null;
        }}
      >
        {children}
      </div>
    </Modal>
  );
}
