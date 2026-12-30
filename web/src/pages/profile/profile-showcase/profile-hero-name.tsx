import { useCallback, useContext, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { CheckIcon, CopyIcon } from "@primer/octicons-react";
import Skeleton from "react-loading-skeleton";
import { userProfileContext } from "@renderer/context";
import { useToast } from "@renderer/hooks";
import { bridge } from "@renderer/platform";

const COPIED_FEEDBACK_MS = 1200;

export function ProfileHeroName() {
  const { userProfile } = useContext(userProfileContext);
  const { showSuccessToast } = useToast();
  const { t } = useTranslation("user_profile");
  const [isCopied, setIsCopied] = useState(false);

  useEffect(() => {
    if (!isCopied) return;
    const timeout = window.setTimeout(
      () => setIsCopied(false),
      COPIED_FEEDBACK_MS
    );
    return () => window.clearTimeout(timeout);
  }, [isCopied]);

  const copyUserId = useCallback(() => {
    if (!userProfile?.id) return;
    void bridge.clipboard.writeText(userProfile.id);
    setIsCopied(true);
    showSuccessToast(t("friend_code_copied"));
  }, [showSuccessToast, t, userProfile?.id]);

  if (!userProfile) return <Skeleton width={200} height={34} />;

  return (
    <div className="profile-showcase-hero__name-row">
      <h1
        className="profile-showcase-hero__name"
        onMouseEnter={({ currentTarget }) => {
          currentTarget.title =
            currentTarget.scrollWidth > currentTarget.clientWidth
              ? userProfile.displayName
              : "";
        }}
      >
        {userProfile.displayName}
      </h1>

      <button
        type="button"
        data-track="profile_copy_code"
        className="profile-showcase-hero__copy"
        onClick={copyUserId}
        title={isCopied ? t("copied") : t("copy_friend_code")}
        aria-label={t("copy_friend_code")}
      >
        {isCopied ? <CheckIcon size={16} /> : <CopyIcon size={16} />}
      </button>
    </div>
  );
}
