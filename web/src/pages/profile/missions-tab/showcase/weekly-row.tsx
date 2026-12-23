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

export const WeeklyRow = memo(function WeeklyRow({
  mission,
}: Readonly<{ mission: Mission }>) {
  const { t } = useTranslation("user_profile");
  const { formatProgress } = useMissionFormat();
  const { claim, pendingAction } = useMissionActions();
  const rowRef = useRef<HTMLLIElement>(null);
  const isReady = mission.isComplete && !mission.isClaimed;

  return (
    <li
      ref={rowRef}
      className={cn("missions-weekly__row", {
        "missions-weekly__row--ready": isReady,
        "missions-weekly__row--claimed": mission.isClaimed,
      })}
    >
      <span className="missions-weekly__icon">
        <PixelIcon name={getMissionIcon(mission)} size={24} />
      </span>
      <div className="missions-weekly__text">
        <h3>{t(getMissionTitleKey(mission))}</h3>
        <p>{t(getMissionDescriptionKey(mission))}</p>
      </div>
      <div className="missions-weekly__right">
        {mission.isClaimed && (
          <span className="missions-weekly__meta">
            <CheckIcon size={16} />
            {t("mission_claimed")}
          </span>
        )}
        {!mission.isComplete && !mission.isClaimed && (
          <span className="missions-weekly__meta">
            {formatProgress(mission)}
            <PendingModerationBadge
              count={mission.pending}
              tooltipId={MISSIONS_TAB_PENDING_TOOLTIP_ID}
            />
          </span>
        )}
        <RewardChips xp={mission.xp} coins={mission.coins} showBoost={false} />
        {isReady && (
          <MissionClaimButton
            isBusy={pendingAction !== null}
            rowRef={rowRef}
            onClaim={(origin) => void claim(mission, origin)}
          />
        )}
        {!mission.isComplete && !mission.isClaimed && (
          <MissionSwapButton mission={mission} rowRef={rowRef} />
        )}
      </div>
    </li>
  );
});
