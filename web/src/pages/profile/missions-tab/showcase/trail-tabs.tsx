import { useEffect, useRef, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import { rampColor } from "@renderer/components/gamification";
import { PIXEL_ICONS } from "@renderer/components/gamification/gamification-art";
import { PixelArt } from "@renderer/components/gamification/pixel-art";
import { useReducedMotion } from "@renderer/hooks";
import type { Trail, TrailKey } from "@types";
import { TRAIL_ICONS } from "../mission-catalog";
import { getTrailProgress, isClaimable } from "./trail-view-model";

const RING_SIZE = 72;
const RING_RADIUS = 33;
const RING_LENGTH = 2 * Math.PI * RING_RADIUS;
const RING_COLOR = rampColor(0.5);
const ICON_SIZE = 24;
const SELECTED_ICON_COLORS = { "#": "#f0f1f7" };
const ICON_COLORS = { "#": "#a6a8b2" };
const SHORT_NAME_KEYS: Partial<Record<TrailKey, string>> = {
  achievements: "widget_achievements_title",
  reviews: "trail_short_reviews",
  likesReceived: "trail_short_likesReceived",
};

function TrailRing({ fraction }: Readonly<{ fraction: number }>) {
  const center = RING_SIZE / 2;

  return (
    <svg viewBox={`0 0 ${RING_SIZE} ${RING_SIZE}`} aria-hidden="true">
      <circle
        cx={center}
        cy={center}
        r={RING_RADIUS}
        stroke="rgba(255, 255, 255, 0.12)"
      />
      {fraction > 0 && (
        <circle
          cx={center}
          cy={center}
          r={RING_RADIUS}
          stroke={RING_COLOR}
          strokeDasharray={`${RING_LENGTH * fraction} ${RING_LENGTH}`}
        />
      )}
    </svg>
  );
}

interface TrailTabsProps {
  trails: Trail[];
  selectedKey: TrailKey;
  panelId: string;
  getTabId: (key: TrailKey) => string;
  isLocked: boolean;
  onSelect: (key: TrailKey) => void;
}

export function TrailTabs({
  trails,
  selectedKey,
  panelId,
  getTabId,
  isLocked,
  onSelect,
}: Readonly<TrailTabsProps>) {
  const { t } = useTranslation("user_profile");
  const isMotionReduced = useReducedMotion();
  const listRef = useRef<HTMLDivElement>(null);
  const isFirstScrollRef = useRef(true);

  useEffect(() => {
    const list = listRef.current;
    const tab = list?.querySelector<HTMLElement>('[aria-selected="true"]');
    if (!list || !tab) return;
    const listRect = list.getBoundingClientRect();
    const tabRect = tab.getBoundingClientRect();
    const isInstant = isFirstScrollRef.current || isMotionReduced;
    isFirstScrollRef.current = false;
    list.scrollTo({
      left:
        list.scrollLeft +
        tabRect.left -
        listRect.left -
        (listRect.width - tabRect.width) / 2,
      behavior: isInstant ? "instant" : "smooth",
    });
  }, [selectedKey, isMotionReduced]);

  const select = (key: TrailKey) => {
    if (!isLocked) onSelect(key);
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const index = trails.findIndex((trail) => trail.key === selectedKey);
    const targets: Record<string, number> = {
      ArrowRight: (index + 1) % trails.length,
      ArrowLeft: (index - 1 + trails.length) % trails.length,
      Home: 0,
      End: trails.length - 1,
    };
    const target = targets[event.key];
    if (target === undefined) return;
    event.preventDefault();
    if (isLocked) return;
    onSelect(trails[target].key);
    listRef.current
      ?.querySelectorAll<HTMLElement>('[role="tab"]')
      [target]?.focus({ preventScroll: true });
  };

  return (
    <div
      ref={listRef}
      className="missions-trail-tabs"
      role="tablist"
      aria-label={t("trails_title")}
      onKeyDown={handleKeyDown}
    >
      {trails.map((trail) => {
        const isSelected = trail.key === selectedKey;
        const { levelInProgress, fraction } = getTrailProgress(trail);

        return (
          <button
            data-track="mission_trail"
            key={trail.key}
            id={getTabId(trail.key)}
            type="button"
            role="tab"
            aria-selected={isSelected}
            aria-controls={panelId}
            aria-disabled={isLocked}
            tabIndex={isSelected ? 0 : -1}
            className={cn("missions-trail-tabs__tab", {
              "missions-trail-tabs__tab--selected": isSelected,
            })}
            onClick={() => select(trail.key)}
          >
            <span className="missions-trail-tabs__ring">
              <TrailRing fraction={fraction} />
              <PixelArt
                rows={PIXEL_ICONS[TRAIL_ICONS[trail.key]]}
                colors={isSelected ? SELECTED_ICON_COLORS : ICON_COLORS}
                size={ICON_SIZE}
              />
            </span>
            <strong>
              {t(SHORT_NAME_KEYS[trail.key] ?? `trail_${trail.key}`)}
            </strong>
            <small>
              {trail.isComplete
                ? t("trail_complete")
                : t("trail_level", { level: levelInProgress })}
            </small>
            {trail.levels.some(isClaimable) && (
              <span
                className="missions-trail-tabs__dot"
                role="img"
                title={t("trail_status_claimable")}
                aria-label={t("trail_status_claimable")}
              />
            )}
          </button>
        );
      })}
    </div>
  );
}
