import { GiftIcon } from "@primer/octicons-react";
import { useTranslation } from "react-i18next";
import { Button } from "@renderer/components";
import { useUserDetails } from "@renderer/hooks";
import { bridge } from "@renderer/platform";
import { AuthPage } from "@shared";
import type { UserProfile } from "@types";

interface ProfileGiftButtonProps {
  userProfile: UserProfile;
  disabled?: boolean;
  iconClassName?: string;
}

export function ProfileGiftButton({
  userProfile,
  disabled,
  iconClassName,
}: Readonly<ProfileGiftButtonProps>) {
  const { t } = useTranslation("user_profile");
  const { userDetails } = useUserDetails();

  return (
    <Button
      data-track="profile_gift"
      theme="cloud"
      onClick={() => {
        if (!userDetails) {
          void bridge.openAuthWindow(AuthPage.SignIn);
          return;
        }

        void bridge.openCheckout({
          path: "/gift",
          recipientId: userProfile.id,
        });
      }}
      disabled={disabled}
    >
      <GiftIcon size={16} className={iconClassName} />
      {t("gift_cloud")}
    </Button>
  );
}
