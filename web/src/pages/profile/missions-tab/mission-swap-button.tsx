import { useRef, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import { useGamificationMissions } from "@renderer/hooks";
import type { Mission } from "@types";
import { useFocusHandover } from "./showcase/use-focus-handover";
import { useMissionActions } from "./use-mission-actions";

interface MissionSwapButtonProps {
  mission: Mission;
  rowRef?: RefObject<HTMLElement | null>;
}

export function MissionSwapButton({
  mission,
  rowRef,
}: Readonly<MissionSwapButtonProps>) {
  const { t } = useTranslation("user_profile");
  const { missions } = useGamificationMissions();
  const { swap, isSwapAffordable, pendingAction } = useMissionActions();
  const buttonRef = useRef<HTMLButtonElement>(null);
  useFocusHandover(buttonRef, rowRef);

  if (!missions) return null;

  const { isFreeAvailable, price } = missions.refresh;
  const canAfford = isSwapAffordable();
  const isPending = pendingAction !== null;
  const isBusy = isPending && rowRef !== undefined;

  let label = t("swap_paid", { price });
  let hint = t("swap_paid_hint", { price });
  if (isFreeAvailable) {
    label = t("swap_free");
    hint = t("swap_free_hint");
  } else if (!canAfford) {
    label = t("swap_no_funds");
    hint = label;
  }

  return (
    <button
      ref={buttonRef}
      data-track="mission_swap"
      type="button"
      className={cn("missions-tab__swap", {
        "missions-tab__swap--no-funds": !canAfford,
        "missions-tab__swap--busy": isBusy,
      })}
      title={hint}
      aria-label={label}
      aria-disabled={!canAfford || isBusy}
      disabled={isPending && !isBusy}
      onClick={isBusy ? undefined : () => void swap(mission)}
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path d="M13 8a5 5 0 1 1-1.6-3.7" />
        <path d="M13 2.5v3h-3" />
      </svg>
    </button>
  );
}
