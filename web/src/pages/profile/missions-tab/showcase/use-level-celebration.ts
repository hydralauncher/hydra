import { useEffect, useRef, useState, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import { launchConfetti } from "@renderer/components/gamification";
import { useAppSelector, useToast } from "@renderer/hooks";
import type { Trail, TrailKey } from "@types";
import {
  SEEN_STORAGE_PREFIX,
  countReached,
  getLevelFraction,
  readSeen,
  writeSeen,
} from "../trail-model";
import { useTrailAmount } from "../use-mission-format";
import { ORBIT_SIZE, getRingRadius } from "./trail-orbits";
import type { Celebration } from "./trail-view-model";

const FILL_PHASE_MS = 1100;
const DONE_PHASE_MS = 2600;
const REDUCED_MOTION_PHASE_MS = 50;
const DOT_SIZE = 18;

const getPhaseMs = (duration: number) =>
  window.matchMedia("(prefers-reduced-motion: reduce)").matches
    ? REDUCED_MOTION_PHASE_MS
    : duration;

const getNewLevels = (trails: Trail[], storageKey: string) => {
  const seen = readSeen(storageKey);
  writeSeen(storageKey, trails);
  if (!seen) return [];

  return trails.flatMap((trail) => {
    const before = seen[trail.key];
    if (!before) return [];
    return trail.levels
      .filter(
        ({ level }) => level > before.reached && level <= countReached(trail)
      )
      .map((level) => ({
        trail: trail.key,
        level: level.level,
        fromFraction:
          level.level === before.reached + 1
            ? getLevelFraction(trail, level, before.current)
            : 0,
      }));
  });
};

const launchFromRing = (orbits: HTMLElement, level: number, total: number) => {
  const rect = orbits.getBoundingClientRect();
  const scale = rect.width / ORBIT_SIZE;
  const top = ORBIT_SIZE / 2 - getRingRadius(level - 1, total);
  launchConfetti(
    new DOMRect(
      rect.left + rect.width / 2 - DOT_SIZE / 2,
      rect.top + top * scale - DOT_SIZE / 2,
      DOT_SIZE,
      DOT_SIZE
    )
  );
};

export function useLevelCelebration(
  trails: Trail[],
  orbitsRef: RefObject<HTMLDivElement | null>,
  onShow: (trail: TrailKey, level: number) => void
) {
  const { t } = useTranslation("user_profile");
  const formatAmount = useTrailAmount();
  const { showSuccessToast } = useToast();
  const userId = useAppSelector((state) => state.userDetails.userDetails?.id);
  const [celebration, setCelebration] = useState<Celebration | null>(null);
  const queueRef = useRef<Omit<Celebration, "phase">[]>([]);

  useEffect(() => {
    if (!userId || trails.length === 0) return;
    queueRef.current.push(
      ...getNewLevels(trails, `${SEEN_STORAGE_PREFIX}${userId}`)
    );
  }, [trails, userId]);

  useEffect(() => {
    if (celebration) return;
    const next = queueRef.current.shift();
    if (!next) return;
    onShow(next.trail, next.level);
    setCelebration({ ...next, phase: "fill" });
  }, [celebration, trails, userId, onShow]);

  useEffect(() => {
    if (!celebration) return;

    if (celebration.phase === "done") {
      const timer = setTimeout(() => {
        onShow(celebration.trail, celebration.level);
        setCelebration(null);
      }, getPhaseMs(DONE_PHASE_MS));
      return () => clearTimeout(timer);
    }

    const timer = setTimeout(() => {
      setCelebration({ ...celebration, phase: "done" });
      const trail = trails.find((item) => item.key === celebration.trail);
      if (!trail) return;
      if (trail.levels.some(({ level }) => level === celebration.level + 1)) {
        onShow(trail.key, celebration.level + 1);
      }
      if (orbitsRef.current) {
        launchFromRing(
          orbitsRef.current,
          celebration.level,
          trail.levels.length
        );
      }
      const threshold =
        trail.levels.find(({ level }) => level === celebration.level)
          ?.threshold ?? 0;
      showSuccessToast(
        t("trail_level_reached_title", {
          amount: formatAmount(trail.key, threshold),
        }),
        t("trail_level_reached_message")
      );
    }, getPhaseMs(FILL_PHASE_MS));
    return () => clearTimeout(timer);
  }, [
    celebration,
    trails,
    orbitsRef,
    onShow,
    formatAmount,
    showSuccessToast,
    t,
  ]);

  return celebration;
}
