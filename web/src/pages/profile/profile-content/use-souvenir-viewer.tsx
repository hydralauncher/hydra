import { useContext, useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { ConfirmationModal } from "@renderer/components";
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
  const { userProfile, isMe, updateSouvenir, removeSouvenir } =
    useContext(userProfileContext);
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
    requestOpenSouvenir,
    confirmContentWarning,
    dismissContentWarning,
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

  const viewer = (
    <>
      <SouvenirLightbox
        souvenir={souvenir}
        items={souvenirs}
        index={openSouvenirIndex}
        isOwner={isMe}
        canLike={Boolean(userDetails)}
        isLiking={Boolean(openSouvenirKey && likingKeys.has(openSouvenirKey))}
        isUpdatingVisibility={Boolean(
          openSouvenirKey && visibilityKeys.has(openSouvenirKey)
        )}
        isDeleting={Boolean(
          openSouvenirKey && deletingKeys.has(openSouvenirKey)
        )}
        isReporting={Boolean(
          openSouvenirKey && reportingKeys.has(openSouvenirKey)
        )}
        isReported={Boolean(
          openSouvenirKey && reportedKeys.has(openSouvenirKey)
        )}
        isContentWarningVisible={Boolean(pendingSouvenir)}
        onClose={closeSouvenir}
        onNavigate={(index) => {
          const nextSouvenir = souvenirs[index];
          return nextSouvenir ? requestOpenSouvenir(nextSouvenir) : false;
        }}
        onLike={(item) => void likeSouvenir(item)}
        onVisibilityChange={(item) => void changeSouvenirVisibility(item)}
        onDelete={deleteSouvenir}
        onReport={reportSouvenir}
      />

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
    </>
  );

  return {
    viewer,
    openSouvenirKey,
    openSouvenirIndex,
    closeSouvenir,
    disableNsfwAlert,
    likingKeys,
    likeSouvenir,
    requestOpenSouvenir,
  };
}
