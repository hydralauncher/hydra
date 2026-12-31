import { useTranslation } from "react-i18next";
import cn from "classnames";
import { PencilIcon } from "@primer/octicons-react";
import { useUserDetails } from "@renderer/hooks";
import { useSubscription } from "@renderer/hooks/use-subscription";
import { useProfileDraft, type MediaKind } from "./profile-draft";
import "./profile-edit.scss";

export function ProfileMediaButton({ kind }: Readonly<{ kind: MediaKind }>) {
  const { t } = useTranslation("user_profile");
  const { isSaving, openMedia, setOpenMedia } = useProfileDraft();
  const { hasActiveSubscription } = useUserDetails();
  const { showHydraCloudModal } = useSubscription();
  const isOpen = openMedia === kind;
  const isLocked = kind === "banner" && !hasActiveSubscription;
  const label = t(`edit_profile_tab_${kind}`);

  const toggle = () => {
    if (isLocked) showHydraCloudModal("customization");
    else setOpenMedia(isOpen ? null : kind);
  };

  return (
    <button
      type="button"
      data-media={kind}
      data-track={isLocked ? "cloud_open" : undefined}
      className={cn("profile-edit__chip", `profile-edit__chip--${kind}`)}
      aria-expanded={isOpen}
      aria-haspopup="dialog"
      aria-label={label}
      disabled={isSaving}
      onClick={toggle}
    >
      <PencilIcon size={14} />
      <span>{label}</span>
    </button>
  );
}
