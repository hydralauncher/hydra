import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import { CLOUD_BOOST_TOOLTIP_ID } from "@renderer/components/gamification";
import type { GamificationProgress } from "@types";
import { ProfileSection } from "../profile-section/profile-section";
import { LevelBox } from "../profile-content/level-box";
import { Tooltip } from "react-tooltip";
import { DailyMissions } from "./daily-missions";
import { MISSIONS_TAB_PENDING_TOOLTIP_ID } from "./pending-moderation-badge";
import { PassivesBox } from "./passives-box";
import { StreakBox } from "./streak-box";
import { TrailsBoard } from "./trails-board";
import { useMissionFormat } from "./use-mission-format";
import { useMissionsRefresh } from "./use-missions-refresh";
import { WeeklyMissions } from "./weekly-missions";
import "./missions-tab.scss";

export function MissionsTab() {
  const { missions, trails, now } = useMissionsRefresh();
  const { formatResetLabel } = useMissionFormat();

  return (
    <div className="missions-tab">
      <div className="missions-tab__layout">
        {missions && (
          <div className="missions-tab__pair">
            <DailyMissions
              period={missions.daily}
              resetLabel={formatResetLabel(missions.daily.resetsAt, now, false)}
            />
            <WeeklyMissions
              period={missions.weekly}
              resetLabel={formatResetLabel(missions.weekly.resetsAt, now, true)}
            />
          </div>
        )}
        {trails && <TrailsBoard trails={trails} />}
      </div>
      <Tooltip id={MISSIONS_TAB_PENDING_TOOLTIP_ID} />
      {createPortal(<Tooltip id={CLOUD_BOOST_TOOLTIP_ID} />, document.body)}
    </div>
  );
}

export function MissionsSidebar({
  progress,
}: Readonly<{ progress: GamificationProgress }>) {
  const { t } = useTranslation("user_profile");

  return (
    <>
      <ProfileSection title={t("level_title")} defaultOpen={true}>
        <LevelBox level={progress} />
      </ProfileSection>
      <ProfileSection title={t("streak_title")} defaultOpen={true}>
        <StreakBox streak={progress.loginStreak} />
      </ProfileSection>
      <ProfileSection title={t("how_to_earn_xp")} defaultOpen={true}>
        <PassivesBox passives={progress.passives} />
      </ProfileSection>
    </>
  );
}
