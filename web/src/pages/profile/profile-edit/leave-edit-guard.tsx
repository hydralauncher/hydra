import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import { ConfirmationModal } from "@renderer/components";
import { isPlainLeftClick } from "../is-plain-left-click";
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
  const navigate = useNavigate();
  const [link, setLink] = useState<HTMLAnchorElement | null>(null);

  useEffect(() => {
    if (!isActive) return undefined;
    const holdLink = (event: MouseEvent) => {
      if (!(event.target instanceof Element) || !isPlainLeftClick(event)) {
        return;
      }
      const clicked = event.target.closest<HTMLAnchorElement>("a[href]");
      if (
        !clicked ||
        (clicked.target && clicked.target !== "_self") ||
        clicked.origin !== window.location.origin ||
        clicked.pathname === window.location.pathname
      ) {
        return;
      }
      event.preventDefault();
      event.stopPropagation();
      setLink(clicked);
    };
    document.addEventListener("click", holdLink, true);
    return () => document.removeEventListener("click", holdLink, true);
  }, [isActive]);

  const leave = () => {
    if (!link) return;
    setLink(null);
    onLeave();
    window.setTimeout(() => {
      if (link.isConnected) link.click();
      else navigate(`${link.pathname}${link.search}${link.hash}`);
    });
  };

  return (
    <ConfirmationModal
      backdropClassName="leave-edit-backdrop"
      visible={link !== null}
      title={t("edit_profile_leave_title")}
      descriptionText={t("edit_profile_leave_description")}
      confirmButtonLabel={t("edit_profile_leave_confirm")}
      cancelButtonLabel={t("edit_profile_leave_stay")}
      confirmButtonTheme="danger"
      onConfirm={leave}
      onClose={() => setLink(null)}
    />
  );
}
