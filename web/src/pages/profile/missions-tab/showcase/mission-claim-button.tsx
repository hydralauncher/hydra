import { useTranslation } from "react-i18next";

interface MissionClaimButtonProps {
  disabled: boolean;
  onClaim: (origin: Element) => void;
}

export function MissionClaimButton({
  disabled,
  onClaim,
}: Readonly<MissionClaimButtonProps>) {
  const { t } = useTranslation("user_profile");

  return (
    <button
      data-track="mission_claim"
      type="button"
      className="missions-claim"
      disabled={disabled}
      onClick={(event) => onClaim(event.currentTarget)}
    >
      {t("claim_reward")}
    </button>
  );
}
