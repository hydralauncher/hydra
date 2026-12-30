import { useTranslation } from "react-i18next";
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
    <>
      <Button
        theme="outline"
        className="edit-bar__ghost"
        aria-disabled={isSaving}
        onClick={() => !isSaving && onCancel()}
      >
        {t("cancel")}
      </Button>
      <Button
        theme="primary"
        aria-disabled={isShownSaving}
        onClick={() => !isSaving && onSave()}
      >
        {isShownSaving ? t("widgets_saving") : t("edit_profile_save")}
      </Button>
    </>
  );
}
