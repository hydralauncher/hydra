import { useState } from "react";
import { useTranslation } from "react-i18next";
import { ConfirmationModal } from "@renderer/components";
import { useHeldNavigation } from "./use-held-navigation";
import "./leave-edit-guard.scss";

interface LeaveEditGuardProps {
  isActive: boolean;
  onLeave: () => void;
}

export function LeaveEditGuard({
  isActive,
  onLeave,
}: Readonly<LeaveEditGuardProps>) {
  const { t } = useTranslation("user_profile");
  const [held, setHeld] = useState<{ resume: () => void } | null>(null);

  useHeldNavigation(isActive, (resume) => setHeld({ resume }));

  const leave = () => {
    if (!held) return;
    setHeld(null);
    onLeave();
    window.setTimeout(held.resume);
  };

  return (
    <ConfirmationModal
      backdropClassName="leave-edit-backdrop"
      visible={held !== null}
      title={t("edit_profile_leave_title")}
      descriptionText={t("edit_profile_leave_description")}
      confirmButtonLabel={t("edit_profile_leave_confirm")}
      cancelButtonLabel={t("edit_profile_leave_stay")}
      confirmButtonTheme="danger"
      onConfirm={leave}
      onClose={() => setHeld(null)}
    />
  );
}
