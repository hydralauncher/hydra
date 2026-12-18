import { useTranslation } from "react-i18next";
import { LockIcon } from "@primer/octicons-react";
import { Button } from "@renderer/components";
import { useSubscription } from "@renderer/hooks/use-subscription";

export function EditProfileBannerLock() {
  const { t } = useTranslation("user_profile");
  const { t: tHydraCloud } = useTranslation("hydra_cloud");
  const { showHydraCloudModal } = useSubscription();

  return (
    <div className="edit-profile-media__lock">
      <span className="edit-profile-media__lock-icon">
        <LockIcon size={20} />
      </span>
      <b>{t("edit_profile_banner_cloud_title")}</b>
      <p>{t("edit_profile_banner_cloud_description")}</p>
      <Button
        data-track="cloud_open"
        theme="outline"
        onClick={() => showHydraCloudModal("customization")}
      >
        {tHydraCloud("learn_more")}
      </Button>
    </div>
  );
}
