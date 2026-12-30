import { useTranslation } from "react-i18next";
import cn from "classnames";
import { PencilIcon } from "@primer/octicons-react";
import { useProfileDraft, type MediaKind } from "./profile-draft";
import "./profile-edit.scss";

export function ProfileMediaButton({ kind }: Readonly<{ kind: MediaKind }>) {
  const { t } = useTranslation("user_profile");
  const { isSaving, openMedia, setOpenMedia } = useProfileDraft();
  const isOpen = openMedia === kind;
  const label = t(`edit_profile_tab_${kind}`);

  return (
    <button
      type="button"
      data-media={kind}
      className={cn("profile-edit__chip", `profile-edit__chip--${kind}`)}
      aria-expanded={isOpen}
      aria-haspopup="dialog"
      aria-label={label}
      disabled={isSaving}
      onClick={() => setOpenMedia(isOpen ? null : kind)}
    >
      <PencilIcon size={14} />
      <span>{label}</span>
    </button>
  );
}
