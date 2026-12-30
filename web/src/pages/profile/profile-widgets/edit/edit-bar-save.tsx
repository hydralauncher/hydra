import { useTranslation } from "react-i18next";
import { XIcon } from "@primer/octicons-react";
import { Button } from "@renderer/components";

interface EditBarSaveProps {
  isSaving: boolean;
  isShownSaving: boolean;
  onCancel: () => void;
  onSave: () => void;
}

export function EditBarSave({
  isSaving,
  isShownSaving,
  onCancel,
  onSave,
}: Readonly<EditBarSaveProps>) {
  const { t } = useTranslation("user_profile");

  return (
    <div className="edit-bar__island">
      <Button
        theme="outline"
        className="edit-bar__cancel"
        aria-label={t("cancel")}
        aria-disabled={isSaving}
        onClick={() => !isSaving && onCancel()}
      >
        <span className="edit-bar__cancel-text">{t("cancel")}</span>
        <XIcon size={16} className="edit-bar__cancel-icon" />
      </Button>
      <Button
        theme="primary"
        aria-disabled={isShownSaving}
        onClick={() => !isSaving && onSave()}
      >
        {isShownSaving ? t("widgets_saving") : t("save")}
      </Button>
    </div>
  );
}
