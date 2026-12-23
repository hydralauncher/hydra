import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import { Tooltip } from "react-tooltip";
import { useGamificationProgress } from "@renderer/hooks";
import type { MissionPeriod } from "@types";
import { TabFailure } from "../../profile-content/showcase/tab-failure";
import { TabSkeleton } from "../../profile-content/showcase/tab-skeleton";
import {
  MISSIONS_TAB_PENDING_TOOLTIP_ID,
  PASSIVES_PENDING_TOOLTIP_ID,
} from "../pending-moderation-badge";
import { useMissionsRefresh } from "../use-missions-refresh";
import { CoinsCard, StreakCard, XpCard } from "./aside-cards";
import { DailyCard } from "./daily-card";
import { MissionsSection } from "./missions-section";
import { TrailsSection } from "./trails-section";
import { useResetLabels } from "./use-reset-labels";
import { WeeklyRow } from "./weekly-row";
import "./missions.scss";

const DAILY_SHAPES = 3;
const WEEKLY_SHAPES = 5;

const getDoneLabel = ({ missions }: MissionPeriod) =>
  `${missions.filter((mission) => mission.isComplete).length} / ${missions.length}`;

export function MissionsView() {
  const { t } = useTranslation("user_profile");
  const {
    missions,
    trails,
    now,
    hasMissionsFailed,
    hasTrailsFailed,
    refreshMissions,
    refreshTrails,
  } = useMissionsRefresh();
  const { progress, refreshProgress } = useGamificationProgress();
  const { formatDailyReset, formatWeeklyReset } = useResetLabels();
  const [isRetryingMissions, setIsRetryingMissions] = useState(false);
  const [isRetryingTrails, setIsRetryingTrails] = useState(false);
  const [hasProgressFailed, setHasProgressFailed] = useState(false);
  const hasProgress = progress !== null;

  useEffect(() => {
    if (hasProgress) return undefined;
    let isCancelled = false;
    void refreshProgress().then((response) => {
      if (!isCancelled && !response) setHasProgressFailed(true);
    });
    return () => {
      isCancelled = true;
    };
  }, [hasProgress, refreshProgress]);

  const retryMissions = async () => {
    setIsRetryingMissions(true);
    await refreshMissions();
    setIsRetryingMissions(false);
  };

  const retryTrails = async () => {
    setIsRetryingTrails(true);
    await refreshTrails();
    setIsRetryingTrails(false);
  };

  const renderMissions = () => {
    if (!missions && hasMissionsFailed && !isRetryingMissions) {
      return (
        <TabFailure
          title={t("missions_load_failed")}
          onRetry={() => void retryMissions()}
        />
      );
    }

    return (
      <>
        <MissionsSection
          title={t("daily_missions")}
          chip={missions ? getDoneLabel(missions.daily) : undefined}
          hint={
            missions
              ? formatDailyReset(missions.daily.resetsAt, now)
              : undefined
          }
        >
          {missions ? (
            <div className="missions-view__daily">
              {missions.daily.missions.map((mission) => (
                <DailyCard key={mission.slot} mission={mission} />
              ))}
            </div>
          ) : (
            <TabSkeleton
              count={DAILY_SHAPES}
              className="missions-view__daily"
              shapeClassName="missions-view__daily-shape"
            />
          )}
        </MissionsSection>
        <MissionsSection
          title={t("weekly_missions")}
          chip={missions ? getDoneLabel(missions.weekly) : undefined}
          hint={
            missions ? formatWeeklyReset(missions.weekly.resetsAt) : undefined
          }
        >
          {missions ? (
            <ul className="missions-weekly">
              {missions.weekly.missions.map((mission) => (
                <WeeklyRow key={mission.slot} mission={mission} />
              ))}
            </ul>
          ) : (
            <TabSkeleton
              count={WEEKLY_SHAPES}
              className="missions-view__weekly-shapes"
              shapeClassName="missions-view__weekly-shape"
            />
          )}
        </MissionsSection>
      </>
    );
  };

  const renderTrails = () => {
    if (trails) return <TrailsSection trails={trails} />;

    if (hasTrailsFailed && !isRetryingTrails) {
      return (
        <TabFailure
          title={t("trails_load_failed")}
          onRetry={() => void retryTrails()}
        />
      );
    }

    return (
      <MissionsSection title={t("trails_title")}>
        <TabSkeleton count={1} shapeClassName="missions-view__board-shape" />
      </MissionsSection>
    );
  };

  const renderProgressShape = (shapeClassName: string) =>
    hasProgressFailed ? null : (
      <TabSkeleton count={1} shapeClassName={shapeClassName} />
    );

  return (
    <div className="missions-view">
      <div className="missions-view__main">
        {renderMissions()}
        {renderTrails()}
      </div>
      <aside className="missions-view__side">
        {progress ? (
          <StreakCard streak={progress.loginStreak} />
        ) : (
          renderProgressShape("missions-view__streak-shape")
        )}
        <CoinsCard
          cloudBoostPercent={
            progress?.cloudBoostPercent ?? missions?.cloudBoostPercent ?? null
          }
        />
        {progress ? (
          <XpCard passives={progress.passives} />
        ) : (
          renderProgressShape("missions-view__xp-shape")
        )}
      </aside>
      {createPortal(
        <>
          <Tooltip id={MISSIONS_TAB_PENDING_TOOLTIP_ID} />
          <Tooltip id={PASSIVES_PENDING_TOOLTIP_ID} />
        </>,
        document.body
      )}
    </div>
  );
}
