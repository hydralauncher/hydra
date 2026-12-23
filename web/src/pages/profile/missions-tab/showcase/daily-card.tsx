import { memo, useRef } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import { CheckIcon } from "@primer/octicons-react";
import { PixelIcon, RewardChips } from "@renderer/components/gamification";
import type { Mission } from "@types";
import {
  getMissionDescriptionKey,
  getMissionIcon,
  getMissionTitleKey,
} from "../mission-catalog";
import { MissionSwapButton } from "../mission-swap-button";
import {
  MISSIONS_TAB_PENDING_TOOLTIP_ID,
  PendingModerationBadge,
} from "../pending-moderation-badge";
import { useMissionActions } from "../use-mission-actions";
import { useMissionFormat } from "../use-mission-format";
import { MissionClaimButton } from "./mission-claim-button";

export const DailyCard = memo(function DailyCard({
  mission,
}: Readonly<{ mission: Mission }>) {
  const { t } = useTranslation("user_profile");
  const { formatProgress } = useMissionFormat();
  const { claim, pendingAction } = useMissionActions();
  const rowRef = useRef<HTMLElement>(null);
  const isReady = mission.isComplete && !mission.isClaimed;

  const renderFooter = () => {
    if (mission.isClaimed) {
      return (
        <>
          <CheckIcon size={16} />
          {t("mission_claimed")}
        </>
      );
    }

    if (isReady) {
      return (
        <MissionClaimButton
          isBusy={pendingAction !== null}
          rowRef={rowRef}
          onClaim={(origin) => void claim(mission, origin)}
        />
      );
    }

    const percent = Math.min(1, mission.current / mission.target) * 100;

    return (
      <>
        <span className="missions-daily__bar" aria-hidden="true">
          <span style={{ width: `${percent}%` }} />
        </span>
        <span className="missions-daily__progress">
          {formatProgress(mission)}
          <PendingModerationBadge
            count={mission.pending}
            tooltipId={MISSIONS_TAB_PENDING_TOOLTIP_ID}
          />
        </span>
        <MissionSwapButton mission={mission} rowRef={rowRef} />
      </>
    );
  };

  return (
    <article
      ref={rowRef}
      className={cn("missions-daily", {
        "missions-daily--ready": isReady,
        "missions-daily--claimed": mission.isClaimed,
      })}
    >
      <span className="missions-daily__icon">
        <PixelIcon name={getMissionIcon(mission)} size={36} />
      </span>
      <h3>{t(getMissionTitleKey(mission))}</h3>
      <p>{t(getMissionDescriptionKey(mission))}</p>
      <RewardChips
        xp={mission.xp}
        coins={mission.coins}
        showBoost={false}
        className="missions-daily__reward"
      />
      <div className="missions-daily__footer">{renderFooter()}</div>
    </article>
  );
});
