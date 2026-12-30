import { useContext, useEffect, useMemo, useRef } from "react";
import { useTranslation } from "react-i18next";
import { ConfirmationModal } from "@renderer/components";
import { PhoneViewer } from "@renderer/components/phone-viewer/phone-viewer";
import { usePhoneLayout } from "@renderer/components/phone-viewer/use-phone-layout";
import {
  toSouvenirCapture,
  type PhoneSouvenirControls,
} from "@renderer/components/phone-viewer/viewer-captures";
import { userProfileContext } from "@renderer/context";
import { useAppSelector, useUserDetails } from "@renderer/hooks";
import {
  findSouvenirByNotificationTarget,
  useSouvenirContentWarning,
} from "@shared";
import type { ProfileSouvenir } from "@types";
import { SouvenirLightbox } from "./souvenir-lightbox";
import { useSouvenirActions } from "./use-souvenir-actions";

interface UseSouvenirViewerOptions {
  souvenirs: ProfileSouvenir[];
  requestedSouvenirId: string | null;
  hasMore: boolean;
  isLoading: boolean;
  onLoadMore: () => void;
  onRequestedSouvenirHandled: () => void;
}

export function useSouvenirViewer({
  souvenirs,
  requestedSouvenirId,
  hasMore,
  isLoading,
  onLoadMore,
  onRequestedSouvenirHandled,
}: Readonly<UseSouvenirViewerOptions>) {
  const {
    userProfile,
    isMe,
    souvenirsTotal,
    hasMoreSouvenirsFailed,
    updateSouvenir,
    removeSouvenir,
  } = useContext(userProfileContext);
  const { userDetails } = useUserDetails();
  const { t } = useTranslation("user_profile");
  const attemptedDeepLinkPagesRef = useRef(new Set<string>());
  const disableNsfwAlert = useAppSelector(
    (state) => state.userPreferences.value?.disableNsfwAlert === true
  );

  const {
    likingKeys,
    visibilityKeys,
    deletingKeys,
    reportingKeys,
    reportedKeys,
    likeSouvenir,
    changeSouvenirVisibility,
    deleteSouvenir,
    reportSouvenir,
  } = useSouvenirActions({
    ownerUserId: userProfile?.id,
    canLike: Boolean(userDetails),
    canReport: Boolean(userDetails) && !isMe,
    updateSouvenir,
    removeSouvenir,
  });
  const {
    openSouvenirKey,
    openSouvenirIndex,
    openSouvenir: souvenir,
    pendingSouvenir,
    needsContentWarning,
    requestOpenSouvenir,
    confirmContentWarning,
    dismissContentWarning,
    leaveSouvenir,
    closeSouvenir,
  } = useSouvenirContentWarning({
    souvenirs,
    disableNsfwAlert,
    ownerUserId: userProfile?.id,
  });

  useEffect(() => {
    attemptedDeepLinkPagesRef.current.clear();
  }, [requestedSouvenirId, userProfile?.id]);

  useEffect(() => {
    if (!requestedSouvenirId || !userProfile?.id) return;

    const normalizedTarget = requestedSouvenirId.toLowerCase();
    const match = findSouvenirByNotificationTarget(
      souvenirs,
      requestedSouvenirId
    );

    if (match) {
      requestOpenSouvenir(match);
      onRequestedSouvenirHandled();
      return;
    }

    if (isLoading) return;
    const pageKey = `${normalizedTarget}:${souvenirs.length}`;
    if (hasMore && !attemptedDeepLinkPagesRef.current.has(pageKey)) {
      attemptedDeepLinkPagesRef.current.add(pageKey);
      onLoadMore();
      return;
    }

    onRequestedSouvenirHandled();
  }, [
    hasMore,
    isLoading,
    onLoadMore,
    onRequestedSouvenirHandled,
    requestOpenSouvenir,
    requestedSouvenirId,
    souvenirs,
    userProfile?.id,
  ]);

  const isPhone = usePhoneLayout() !== null;
  const captures = useMemo(() => souvenirs.map(toSouvenirCapture), [souvenirs]);

  const controls: PhoneSouvenirControls = {
    souvenir,
    ownerId: userProfile?.id ?? null,
    isOwner: isMe,
    canLike: Boolean(userDetails),
    isLiking: Boolean(openSouvenirKey && likingKeys.has(openSouvenirKey)),
    isUpdatingVisibility: Boolean(
      openSouvenirKey && visibilityKeys.has(openSouvenirKey)
    ),
    isDeleting: Boolean(openSouvenirKey && deletingKeys.has(openSouvenirKey)),
    isReporting: Boolean(openSouvenirKey && reportingKeys.has(openSouvenirKey)),
    isReported: Boolean(openSouvenirKey && reportedKeys.has(openSouvenirKey)),
    isContentWarningVisible: Boolean(pendingSouvenir),
    needsContentWarning,
    onOpen: requestOpenSouvenir,
    onLeave: leaveSouvenir,
    onClose: closeSouvenir,
    onLike: (item) => void likeSouvenir(item),
    onVisibilityChange: (item) => void changeSouvenirVisibility(item),
    onDelete: deleteSouvenir,
    onReport: reportSouvenir,
  };

  const contentWarning = (
    <ConfirmationModal
      visible={Boolean(pendingSouvenir)}
      title={t("souvenir_content_warning_title")}
      descriptionText={t("souvenir_content_warning_description", {
        title: pendingSouvenir?.gameTitle ?? t("unknown_game"),
      })}
      confirmButtonLabel={t("allow_nsfw_content", {
        ns: "game_details",
      })}
      cancelButtonLabel={t("refuse_nsfw_content", {
        ns: "game_details",
      })}
      onConfirm={confirmContentWarning}
      onClose={dismissContentWarning}
      clickOutsideToClose={false}
    />
  );

  const viewer = (
    <>
      {isPhone ? (
        <PhoneViewer
          items={captures}
          total={hasMore ? souvenirsTotal : souvenirs.length}
          souvenirs={controls}
          onLoadMore={
            hasMore && !isLoading && !hasMoreSouvenirsFailed
              ? onLoadMore
              : undefined
          }
        />
      ) : (
        <SouvenirLightbox
          {...controls}
          items={souvenirs}
          index={openSouvenirIndex}
          onNavigate={(index) => {
            const nextSouvenir = souvenirs[index];
            return nextSouvenir ? requestOpenSouvenir(nextSouvenir) : false;
          }}
        />
      )}
      {contentWarning}
    </>
  );

  return {
    viewer,
    controls,
    contentWarning,
    openSouvenirKey,
    openSouvenirIndex,
    closeSouvenir,
    disableNsfwAlert,
    likingKeys,
    likeSouvenir,
    requestOpenSouvenir,
  };
}
