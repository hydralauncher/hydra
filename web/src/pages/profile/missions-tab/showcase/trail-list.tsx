import { useRef, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import type { Trail } from "@types";
import { useTrailAmount } from "../use-mission-format";
import { getRingColor } from "./trail-orbits";
import { getAmountAt, type TrailLevelView } from "./trail-view-model";

interface TrailListProps {
  trail: Trail;
  views: TrailLevelView[];
  selectedLevel: number;
  onSelect: (level: number) => void;
}

export function TrailList({
  trail,
  views,
  selectedLevel,
  onSelect,
}: Readonly<TrailListProps>) {
  const { t } = useTranslation("user_profile");
  const formatAmount = useTrailAmount();
  const listRef = useRef<HTMLDivElement>(null);
  const rows = views
    .map((view, index) => ({ view, color: getRingColor(index, views.length) }))
    .reverse();
  const filling = views.find((view) => view.state === "current");
  const amount = filling
    ? getAmountAt(trail, filling.level, filling.fraction)
    : trail.current;

  const handleKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const index = rows.findIndex(
      ({ view }) => view.level.level === selectedLevel
    );
    const last = rows.length - 1;
    const targets: Record<string, number> = {
      ArrowDown: Math.min(last, index + 1),
      ArrowUp: Math.max(0, index - 1),
      Home: 0,
      End: last,
    };
    const target = targets[event.key];
    if (target === undefined) return;
    event.preventDefault();
    onSelect(rows[target].view.level.level);
    listRef.current
      ?.querySelectorAll<HTMLElement>('[role="option"]')
      [target]?.focus();
  };

  const getStateLabel = ({ state, fraction }: TrailLevelView) => {
    switch (state) {
      case "claimable":
        return t("trail_row_ready");
      case "claimed":
        return t("trail_wheel_done");
      case "current":
        return `${Math.floor(fraction * 100)}%`;
      default:
        return t("trail_wheel_locked");
    }
  };

  return (
    <div className="missions-levels">
      <h3>{t(`trail_${trail.key}`)}</h3>
      <span className="missions-levels__amount">
        {t("trail_so_far", { amount: formatAmount(trail.key, amount) })}
      </span>
      <div
        ref={listRef}
        className="missions-levels__list"
        role="listbox"
        aria-label={t("trail_wheel_label", { trail: t(`trail_${trail.key}`) })}
        onKeyDown={handleKeyDown}
      >
        {rows.map(({ view, color }) => {
          const { level, state } = view;
          const isSelected = level.level === selectedLevel;

          return (
            <button
              data-track="mission_trail"
              key={level.level}
              type="button"
              role="option"
              aria-selected={isSelected}
              tabIndex={isSelected ? 0 : -1}
              className={cn("missions-levels__row", {
                "missions-levels__row--selected": isSelected,
                "missions-levels__row--locked": state === "locked",
              })}
              onClick={() => onSelect(level.level)}
            >
              <i
                style={state === "locked" ? undefined : { background: color }}
              />
              <strong>{formatAmount(trail.key, level.threshold)}</strong>
              <span>{getStateLabel(view)}</span>
            </button>
          );
        })}
      </div>
    </div>
  );
}
