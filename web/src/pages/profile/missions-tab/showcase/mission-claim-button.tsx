import { useRef, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import { useFocusHandover } from "./use-focus-handover";

interface MissionClaimButtonProps {
  isBusy: boolean;
  rowRef: RefObject<HTMLElement | null>;
  onClaim: (origin: Element) => void;
}

export function MissionClaimButton({
  isBusy,
  rowRef,
  onClaim,
}: Readonly<MissionClaimButtonProps>) {
  const { t } = useTranslation("user_profile");
  const buttonRef = useRef<HTMLButtonElement>(null);
  useFocusHandover(buttonRef, rowRef);

  return (
    <button
      ref={buttonRef}
      data-track="mission_claim"
      type="button"
      className="missions-claim"
      aria-disabled={isBusy}
      onClick={isBusy ? undefined : (event) => onClaim(event.currentTarget)}
    >
      {t("claim_reward")}
    </button>
  );
}
