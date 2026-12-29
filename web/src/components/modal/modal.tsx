import { useCallback, useEffect, useId, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { XIcon } from "@primer/octicons-react";

import "./modal.scss";

import { Backdrop } from "../backdrop/backdrop";
import { useFocusTrap } from "@renderer/hooks/use-focus-trap";
import { useTranslation } from "react-i18next";
import cn from "classnames";

export interface ModalProps {
  visible: boolean;
  title?: React.ReactNode;
  headerContent?: React.ReactNode;
  description?: React.ReactNode;
  onClose: () => void;
  onCloseStart?: () => void;
  large?: boolean;
  noContentPadding?: boolean;
  children: React.ReactNode;
  clickOutsideToClose?: boolean;
  canClose?: boolean;
  trapFocus?: boolean;
  className?: string;
  backdropClassName?: string;
}

export function Modal({
  visible,
  title,
  headerContent,
  description,
  onClose,
  onCloseStart,
  large,
  noContentPadding,
  children,
  clickOutsideToClose = true,
  canClose = true,
  trapFocus = false,
  className,
  backdropClassName,
}: ModalProps) {
  const [isClosing, setIsClosing] = useState(false);
  const [portalTarget, setPortalTarget] = useState<Element | null>(null);
  const modalContentRef = useRef<HTMLDivElement | null>(null);
  const titleId = useId();
  const descriptionId = useId();

  const { t } = useTranslation("modal");

  useFocusTrap(modalContentRef, trapFocus && visible);

  const handleCloseClick = useCallback(() => {
    if (!canClose) return;

    onCloseStart?.();
    setIsClosing(true);
    const zero = performance.now();

    requestAnimationFrame(function animateClosing(time) {
      if (time - zero <= 400) {
        requestAnimationFrame(animateClosing);
      } else {
        onClose();
        setIsClosing(false);
      }
    });
  }, [canClose, onClose, onCloseStart]);

  const isTopMostModal = () => {
    const openModals = document.querySelectorAll("[role=dialog], dialog[open]");

    return (
      openModals.length &&
      openModals[openModals.length - 1] === modalContentRef.current
    );
  };

  useEffect(() => {
    if (visible) {
      const onKeyDown = (e: KeyboardEvent) => {
        if (e.key === "Escape" && isTopMostModal()) {
          handleCloseClick();
        }
      };

      window.addEventListener("keydown", onKeyDown);

      return () => {
        window.removeEventListener("keydown", onKeyDown);
      };
    }

    return () => {};
  }, [handleCloseClick, visible]);

  useEffect(() => {
    if (clickOutsideToClose) {
      const onPointerDown = (e: PointerEvent) => {
        if (!isTopMostModal()) return;
        const target = e.target as Element | null;

        const hasOpenDropdownMenu =
          document.querySelector(".dropdown-menu__content") !== null;

        if (hasOpenDropdownMenu && !modalContentRef.current?.contains(target)) {
          return;
        }

        if (modalContentRef.current) {
          const clickedWithinModal = modalContentRef.current.contains(
            e.target as Node
          );

          if (!clickedWithinModal) {
            handleCloseClick();
          }
        }
      };

      window.addEventListener("pointerdown", onPointerDown, true);

      return () => {
        window.removeEventListener("pointerdown", onPointerDown, true);
      };
    }

    return () => {};
  }, [clickOutsideToClose, handleCloseClick]);

  if (visible && portalTarget === null) {
    setPortalTarget(document.fullscreenElement ?? document.body);
  } else if (!visible && portalTarget !== null) {
    setPortalTarget(null);
  }

  if (!visible) return null;

  return createPortal(
    <Backdrop isClosing={isClosing} className={backdropClassName}>
      <div
        className={cn(
          "modal",
          {
            "modal--closing": isClosing,
            "modal--large": large,
          },
          className
        )}
        role="dialog"
        aria-labelledby={title && !headerContent ? titleId : undefined}
        aria-describedby={description ? descriptionId : undefined}
        ref={modalContentRef}
        data-hydra-dialog
      >
        <div
          className={cn("modal__header", {
            "modal__header--custom": headerContent,
          })}
        >
          {headerContent ?? (
            <div className="modal__header-title">
              <h3 id={titleId}>{title}</h3>
              {description && <p id={descriptionId}>{description}</p>}
            </div>
          )}

          <button
            type="button"
            onClick={handleCloseClick}
            disabled={!canClose}
            className="modal__close-button"
            aria-label={t("close")}
          >
            <XIcon className="modal__close-button-icon" size={24} />
          </button>
        </div>
        <div
          className={cn("modal__content", {
            "modal__content--no-padding": noContentPadding,
          })}
        >
          {children}
        </div>
      </div>
    </Backdrop>,
    portalTarget ?? document.body
  );
}
