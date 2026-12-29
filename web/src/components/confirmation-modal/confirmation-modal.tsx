import { Button, type ButtonProps } from "../button/button";
import { Modal, type ModalProps } from "../modal/modal";
import { useFocusTrap } from "@renderer/hooks/use-focus-trap";
import { useRef, type ReactNode } from "react";

import "./confirmation-modal.scss";

export interface ConfirmationModalProps extends Omit<ModalProps, "children"> {
  confirmButtonLabel: string;
  cancelButtonLabel: string;
  descriptionText: string;

  onConfirm: () => void;
  onCancel?: () => void;

  buttonsIsDisabled?: boolean;
  trapFocus?: boolean;
  confirmButtonIcon?: ReactNode;
  confirmButtonTheme?: ButtonProps["theme"];
  children?: ReactNode;
}

export function ConfirmationModal({
  confirmButtonLabel,
  cancelButtonLabel,
  descriptionText,
  onConfirm,
  onCancel,
  buttonsIsDisabled = false,
  trapFocus = false,
  confirmButtonIcon,
  confirmButtonTheme = "primary",
  children,
  ...props
}: ConfirmationModalProps) {
  const contentRef = useRef<HTMLDivElement>(null);

  useFocusTrap(contentRef, trapFocus && props.visible);

  const handleCancelClick = () => {
    if (onCancel) {
      onCancel();
      return;
    }

    props.onClose();
  };

  return (
    <Modal {...props}>
      <div ref={contentRef} className="confirmation-modal">
        <p className="confirmation-modal__description">{descriptionText}</p>
        {children}

        <div className="confirmation-modal__actions">
          <Button
            theme="outline"
            disabled={buttonsIsDisabled}
            onClick={handleCancelClick}
          >
            {cancelButtonLabel}
          </Button>
          <Button
            theme={confirmButtonTheme}
            disabled={buttonsIsDisabled}
            onClick={onConfirm}
          >
            {confirmButtonIcon}
            {confirmButtonLabel}
          </Button>
        </div>
      </div>
    </Modal>
  );
}
