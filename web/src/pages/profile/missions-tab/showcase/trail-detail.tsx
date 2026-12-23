import { useRef } from "react";
import { useTranslation } from "react-i18next";
import { RewardChips } from "@renderer/components/gamification";
import { useFormat } from "@renderer/hooks";
import type { Trail } from "@types";
import {
  MISSIONS_TAB_PENDING_TOOLTIP_ID,
  PendingModerationBadge,
} from "../pending-moderation-badge";
import { useMissionActions } from "../use-mission-actions";
import { useTrailAmount } from "../use-mission-format";
import { MissionClaimButton } from "./mission-claim-button";
import { getAmountAt, type TrailLevelView } from "./trail-view-model";

interface TrailDetailProps {
  trail: Trail;
  view: TrailLevelView;
  isLocked: boolean;
}

export function TrailDetail({
  trail,
  view,
  isLocked,
}: Readonly<TrailDetailProps>) {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const formatAmount = useTrailAmount();
  const { claimTrail, pendingAction } = useMissionActions();
  const detailRef = useRef<HTMLDivElement>(null);
  const { level, state, fraction } = view;

  const getStatus = () => {
    switch (state) {
      case "claimable":
        return t("trail_note_claimable");
      case "claimed":
        return t("trail_status_claimed");
      case "current": {
        const current = getAmountAt(trail, level, fraction);
        return t("trail_status_current", {
          current: formatNumber(current),
          target: formatNumber(level.threshold),
          remaining: formatNumber(level.threshold - current),
        });
      }
      default: {
        const previous = trail.levels.find(
          (candidate) => candidate.level === level.level - 1
        );
        return t("trail_note_locked", {
          previous: formatAmount(trail.key, previous?.threshold ?? 0),
        });
      }
    }
  };

  return (
    <div ref={detailRef} className="missions-detail">
      <div className="missions-detail__text">
        <small>{t("trail_level", { level: level.level })}</small>
        <strong>{formatAmount(trail.key, level.threshold)}</strong>
        <span>
          {getStatus()}
          {state === "current" && (
            <PendingModerationBadge
              count={trail.pending}
              tooltipId={MISSIONS_TAB_PENDING_TOOLTIP_ID}
            />
          )}
        </span>
      </div>
      <RewardChips xp={level.xp} coins={level.coins} showBoost={false} />
      {state === "claimable" && (
        <MissionClaimButton
          isBusy={isLocked || pendingAction !== null}
          rowRef={detailRef}
          onClaim={(origin) => void claimTrail(trail.key, level.level, origin)}
        />
      )}
    </div>
  );
}
