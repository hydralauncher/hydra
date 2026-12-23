import { Trans, useTranslation } from "react-i18next";
import { Link } from "react-router";
import {
  DeviceCameraIcon,
  FilterIcon,
  ImageIcon,
  LockIcon,
  TrophyIcon,
} from "@primer/octicons-react";
import HydraIcon from "@renderer/assets/icons/hydra.svg?react";
import { Button } from "@renderer/components";
import { useAppSelector } from "@renderer/hooks";
import { useSubscription } from "@renderer/hooks/use-subscription";
import { bridge } from "@renderer/platform";
import {
  buildSettingsPath,
  formatScreenshotHotkey,
  isAchievementSouvenirsEnabled,
  resolveScreenshotPreferences,
} from "@shared";
import { TabEmpty } from "./tab-empty";

export function CapturesFilterEmpty({
  onShowAll,
}: Readonly<{ onShowAll: () => void }>) {
  const { t } = useTranslation("user_profile");

  return (
    <TabEmpty
      icon={FilterIcon}
      title={t("widget_empty_filter_title")}
      text={t("filter_try_another")}
    >
      <Button theme="outline" onClick={onShowAll}>
        {t("widget_empty_filter_all")}
      </Button>
    </TabEmpty>
  );
}

interface CapturesEmptyProps {
  isMe: boolean;
  name: string;
}

export function CapturesEmpty({ isMe, name }: Readonly<CapturesEmptyProps>) {
  const { t } = useTranslation(["user_profile", "screenshots"]);
  const hotkey = useAppSelector((state) =>
    formatScreenshotHotkey(
      resolveScreenshotPreferences(state.userPreferences.value).hotkey
    )
  );

  if (!isMe) {
    return (
      <TabEmpty
        icon={ImageIcon}
        title={t("no_user_screenshots", { ns: "screenshots" })}
        text={t("shots_empty_visitor_text", { name })}
      />
    );
  }

  return (
    <TabEmpty
      icon={DeviceCameraIcon}
      title={t("no_screenshots", { ns: "screenshots" })}
      text={t("shots_empty_text")}
    >
      <p className="captures__tip">
        <Trans
          i18nKey="no_screenshots_hotkey_tip"
          ns="screenshots"
          values={{ hotkey }}
          components={[<kbd key="hotkey" />]}
        />
      </p>
    </TabEmpty>
  );
}

interface SouvenirsEmptyProps {
  isMe: boolean;
  hasCloud: boolean;
}

export function SouvenirsEmpty({
  isMe,
  hasCloud,
}: Readonly<SouvenirsEmptyProps>) {
  const { t } = useTranslation(["user_profile", "hydra_cloud"]);
  const { showHydraCloudModal } = useSubscription();
  const isCaptureEnabled = useAppSelector((state) =>
    isAchievementSouvenirsEnabled(
      state.userPreferences.value?.enableAchievementSouvenirs,
      bridge.platform
    )
  );

  if (!isMe) {
    return (
      <TabEmpty
        icon={TrophyIcon}
        title={t("souvenirs_empty_title")}
        text={t("no_user_souvenirs_description")}
      />
    );
  }

  if (!hasCloud) {
    return (
      <TabEmpty
        icon={LockIcon}
        title={t("souvenirs_cloud_title")}
        text={t("souvenirs_cloud_description")}
      >
        <Button
          theme="outline"
          data-track="cloud_open"
          onClick={() => showHydraCloudModal("achievements")}
        >
          <HydraIcon className="captures__cloud-icon" />
          {t("learn_more", { ns: "hydra_cloud" })}
        </Button>
      </TabEmpty>
    );
  }

  if (!isCaptureEnabled) {
    return (
      <TabEmpty
        icon={TrophyIcon}
        title={t("souvenirs_disabled_title")}
        text={t("souvenirs_disabled_description")}
      >
        <Link
          className="button button--outline"
          to={buildSettingsPath("content_gameplay", {
            anchor: "achievement-souvenirs",
          })}
        >
          {t("open_souvenir_settings")}
        </Link>
      </TabEmpty>
    );
  }

  return (
    <TabEmpty
      icon={TrophyIcon}
      title={t("souvenirs_empty_title")}
      text={t("souvenirs_empty_text")}
    />
  );
}
