import { useContext, useEffect } from "react";
import { useTranslation } from "react-i18next";
import { Modal } from "@renderer/components";
import { userProfileContext } from "@renderer/context";
import { RecentGamesBox } from "../recent-games-box";
import { UserStatsBox } from "../user-stats-box";
import "./stats-modal.scss";

interface StatsModalProps {
  visible: boolean;
  onClose: () => void;
}

export function StatsModal({ visible, onClose }: Readonly<StatsModalProps>) {
  const { t } = useTranslation("user_profile");
  const { userProfile, isMe, getUserStats } = useContext(userProfileContext);

  useEffect(() => {
    if (visible) void getUserStats(undefined, true);
  }, [getUserStats, visible]);

  return (
    <Modal visible={visible} title={t("stats_and_activity")} onClose={onClose}>
      <div className="stats-modal">
        <UserStatsBox hasGroupedAchievements />
        <h3 className="stats-modal__title">{t("activity")}</h3>
        {userProfile?.recentGames.length ? (
          <RecentGamesBox />
        ) : (
          <div className="stats-modal__empty">
            <p>{t("no_recent_activity_title")}</p>
            {isMe && <p>{t("no_recent_activity_description")}</p>}
          </div>
        )}
      </div>
    </Modal>
  );
}
