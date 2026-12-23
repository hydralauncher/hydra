import { useCallback, useContext } from "react";
import { useTranslation } from "react-i18next";
import { userProfileContext } from "@renderer/context";
import { readStoredSouvenirSort } from "@renderer/helpers";
import { useAppSelector, useUserDetails } from "@renderer/hooks";
import { bridge } from "@renderer/platform";
import {
  buildProfilePath,
  buildSettingsPath,
  isAchievementSouvenirsEnabled,
} from "@shared";
import { ScreenshotsTab } from "../screenshots-tab";
import { SouvenirsTab } from "../souvenirs-tab";
import { useSouvenirViewer } from "../use-souvenir-viewer";
import { TabChips } from "./tab-chips";

export interface CapturesViewProps {
  kind: "all" | "souvenirs";
  showScreenshots: boolean;
  requestedSouvenirId: string | null;
  requestedScreenshotId: string | null;
  onRequestedSouvenirHandled: () => void;
  onRequestedScreenshotHandled: () => void;
}

const ignoreTotal = () => undefined;

export function CapturesView({
  kind,
  showScreenshots,
  requestedSouvenirId,
  requestedScreenshotId,
  onRequestedSouvenirHandled,
  onRequestedScreenshotHandled,
}: Readonly<CapturesViewProps>) {
  const { t } = useTranslation(["user_profile", "screenshots"]);
  const {
    userProfile,
    isMe,
    souvenirs,
    hasReachedSouvenirLimit,
    souvenirsHiddenReason,
    hasMoreSouvenirs,
    isLoadingSouvenirs,
    getUserSouvenirs,
    loadMoreSouvenirs,
  } = useContext(userProfileContext);
  const { userDetails } = useUserDetails();
  const isCaptureEnabled = useAppSelector((state) =>
    isAchievementSouvenirsEnabled(
      state.userPreferences.value?.enableAchievementSouvenirs,
      bridge.platform
    )
  );
  const loadMore = useCallback(
    () => void loadMoreSouvenirs(readStoredSouvenirSort()),
    [loadMoreSouvenirs]
  );
  const {
    viewer,
    disableNsfwAlert,
    likingKeys,
    likeSouvenir,
    requestOpenSouvenir,
  } = useSouvenirViewer({
    souvenirs,
    requestedSouvenirId,
    hasMore: hasMoreSouvenirs,
    isLoading: isLoadingSouvenirs,
    onLoadMore: loadMore,
    onRequestedSouvenirHandled,
  });

  if (!userProfile) return null;

  return (
    <>
      {showScreenshots && (
        <TabChips
          label={t("tab_title", { ns: "screenshots" })}
          chips={[
            {
              key: "all",
              label: t("shots_all"),
              isSelected: kind === "all",
              to: buildProfilePath(userProfile.id, "screenshots"),
            },
            {
              key: "souvenirs",
              label: t("souvenirs"),
              isSelected: kind === "souvenirs",
              to: buildProfilePath(userProfile.id, "souvenirs"),
            },
          ]}
        />
      )}

      {kind === "all" ? (
        <ScreenshotsTab
          userId={userProfile.id}
          isMe={isMe}
          requestedScreenshotId={requestedScreenshotId}
          onRequestedScreenshotHandled={onRequestedScreenshotHandled}
          onTotalUpdate={ignoreTotal}
        />
      ) : (
        <SouvenirsTab
          achievements={souvenirs}
          hasReachedLimit={hasReachedSouvenirLimit}
          hiddenReason={souvenirsHiddenReason}
          canLike={Boolean(userDetails)}
          hasMore={hasMoreSouvenirs}
          isLoading={isLoadingSouvenirs}
          isEnabled={isCaptureEnabled}
          isMe={isMe}
          userId={userProfile.id}
          visibility={userProfile.souvenirsVisibility}
          hasActiveSubscription={Boolean(userProfile.hasActiveSubscription)}
          disableNsfwAlert={disableNsfwAlert}
          likingKeys={likingKeys}
          onSouvenirClick={requestOpenSouvenir}
          onLikeClick={(item) => void likeSouvenir(item)}
          onReload={getUserSouvenirs}
          onLoadMore={loadMoreSouvenirs}
          settingsPath={buildSettingsPath("content_gameplay", {
            anchor: "achievement-souvenirs",
          })}
        />
      )}

      {viewer}
    </>
  );
}
