import { useCallback, useRef } from "react";
import { useTranslation } from "react-i18next";
import { TrashIcon } from "@primer/octicons-react";
import { Button } from "@renderer/components";
import { useDismiss } from "./use-dismiss";
import { useKeepInside } from "./use-keep-inside";

interface ClearAllButtonProps {
  count: number;
  title?: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onConfirm: () => void;
}

export function ClearAllButton({
  count,
  title,
  open,
  onOpenChange,
  onConfirm,
}: Readonly<ClearAllButtonProps>) {
  const { t } = useTranslation("user_profile");
  const ref = useRef<HTMLDivElement>(null);
  const confirmRef = useRef<HTMLDivElement>(null);
  const close = useCallback(() => onOpenChange(false), [onOpenChange]);
  const isConfirming = open && count > 0;
  useDismiss(isConfirming, ref, close);
  useKeepInside(confirmRef, isConfirming);

  return (
    <div className="edit-bar__anchor" ref={ref}>
      <Button
        theme="outline"
        className="edit-bar__ghost"
        aria-disabled={count === 0}
        aria-expanded={open}
        aria-label={t("widgets_clear_all")}
        title={title}
        onClick={() => count > 0 && onOpenChange(!open)}
      >
        <TrashIcon size={16} />
        <span className="edit-bar__clear-text">{t("widgets_clear_all")}</span>
      </Button>
      {isConfirming && (
        <div className="clear-confirm" role="alertdialog" ref={confirmRef}>
          <b>{t("widgets_clear_title", { count })}</b>
          <p>{t("widgets_clear_body")}</p>
          <div className="clear-confirm__actions">
            <Button theme="outline" size="small" onClick={close}>
              {t("widgets_cancel")}
            </Button>
            <Button
              theme="outline"
              size="small"
              className="tray-panel__danger"
              onClick={onConfirm}
            >
              {t("widgets_clear_confirm")}
            </Button>
          </div>
        </div>
      )}
    </div>
  );
}
