import { memo, useCallback, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { Trail, TrailKey } from "@types";
import { countReached, getDefaultLevel, getDefaultTrail } from "../trail-model";
import { useTrailAmount } from "../use-mission-format";
import { MissionsSection } from "./missions-section";
import { TrailDetail } from "./trail-detail";
import { TrailList } from "./trail-list";
import { TrailOrbits } from "./trail-orbits";
import { TrailTabs } from "./trail-tabs";
import { getLevelViews, isClaimable } from "./trail-view-model";
import { useLevelCelebration } from "./use-level-celebration";

interface PickedLevel {
  level: number;
  wasClaimable: boolean;
}

export const TrailsSection = memo(function TrailsSection({
  trails,
}: Readonly<{ trails: Trail[] }>) {
  const { t } = useTranslation("user_profile");
  const formatAmount = useTrailAmount();
  const id = useId();
  const orbitsRef = useRef<HTMLDivElement>(null);
  const trailsRef = useRef(trails);
  trailsRef.current = trails;
  const [trailKey, setTrailKey] = useState(() => getDefaultTrail(trails));
  const [picked, setPicked] = useState<PickedLevel | null>(null);

  const showLevel = useCallback((key: TrailKey, level: number) => {
    const levels = trailsRef.current.find((trail) => trail.key === key)?.levels;
    const target = levels?.find((candidate) => candidate.level === level);
    setTrailKey(key);
    setPicked({
      level,
      wasClaimable: target !== undefined && isClaimable(target),
    });
  }, []);

  const celebration = useLevelCelebration(trails, orbitsRef, showLevel);

  const trail = trails.find((item) => item.key === trailKey) ?? trails[0];
  if (!trail) return null;

  const pickedLevel = trail.levels.find(
    (level) => level.level === picked?.level
  );
  const isPickClaimed = picked?.wasClaimable && pickedLevel?.isClaimed;
  const selectedLevel =
    pickedLevel && !isPickClaimed ? pickedLevel.level : getDefaultLevel(trail);

  const shownCelebration =
    celebration?.trail === trail.key ? celebration : null;
  const views = getLevelViews(trail, shownCelebration);
  const selectedView =
    views.find((view) => view.level.level === selectedLevel) ?? views[0];
  const celebratedLevel = trail.levels.find(
    (level) => level.level === shownCelebration?.level
  );
  const levelsDone = trails.reduce((sum, item) => sum + countReached(item), 0);
  const panelId = `${id}-panel`;
  const getTabId = (key: TrailKey) => `${id}-${key}`;
  const selectLevel = (level: number) => showLevel(trail.key, level);

  return (
    <MissionsSection
      title={t("trails_title")}
      chip={t("trail_levels_done", { count: levelsDone })}
    >
      <TrailTabs
        trails={trails}
        selectedKey={trail.key}
        panelId={panelId}
        getTabId={getTabId}
        isLocked={celebration !== null}
        onSelect={(key) => {
          setTrailKey(key);
          setPicked(null);
        }}
      />
      <div
        id={panelId}
        className="missions-board"
        role="tabpanel"
        aria-labelledby={getTabId(trail.key)}
      >
        <TrailOrbits
          trailKey={trail.key}
          views={views}
          selectedLevel={selectedLevel}
          celebration={shownCelebration}
          bannerText={formatAmount(trail.key, celebratedLevel?.threshold ?? 0)}
          orbitsRef={orbitsRef}
          onSelect={selectLevel}
        />
        <TrailList
          trail={trail}
          views={views}
          selectedLevel={selectedLevel}
          onSelect={selectLevel}
        />
        <TrailDetail
          trail={trail}
          view={selectedView}
          isLocked={celebration !== null}
        />
      </div>
    </MissionsSection>
  );
});
