import { useCallback, useEffect } from "react";
import {
  setGamificationFeatures,
  setGamificationProgress,
} from "@renderer/features";
import { logger } from "@renderer/logger";
import type { GamificationProgress } from "@types";
import { useAppDispatch, useAppSelector, useAppStore } from "./redux";
import {
  Feature,
  loadFeatures,
  readCachedFeatures,
  readDevForcedFeatures,
} from "./use-feature";

import { bridge } from "@renderer/platform";
const PROGRESS_REFRESH_INTERVAL_MS = 8 * 60 * 60 * 1000;
const SESSION_SYNC_REFRESH_DELAY_MS = 2000;

export function useGamificationProgress() {
  const dispatch = useAppDispatch();
  const progress = useAppSelector((state) => state.gamification.progress);
  const isEnabled = useAppSelector((state) => state.gamification.isEnabled);

  const store = useAppStore();

  const refreshProgress = useCallback(async () => {
    if (!isEnabled) return null;
    try {
      const readRevision = () => store.getState().gamification.coinsRevision;
      let revision: number;
      let response: GamificationProgress;
      do {
        revision = readRevision();
        response =
          await bridge.hydraApi.get<GamificationProgress>("/profile/progress");
      } while (revision !== readRevision());
      dispatch(setGamificationProgress(response));
      return response;
    } catch (error) {
      logger.error("Failed to load gamification progress", error);
      return null;
    }
  }, [dispatch, isEnabled, store]);

  return { progress, refreshProgress };
}

const toGamificationFeatures = (features: string[], isLoaded: boolean) => {
  const enabled = [...features, ...readDevForcedFeatures()];
  return {
    isEnabled: enabled.includes(Feature.Gamification),
    isShopEnabled: enabled.includes(Feature.GamificationShop),
    isLoaded,
  };
};

/** Reads the gamification flags on start and whenever the signed-in user changes. */
export function useGamificationFeatureSync() {
  const dispatch = useAppDispatch();
  const userId = useAppSelector((state) => state.userDetails.userDetails?.id);

  useEffect(() => {
    dispatch(
      setGamificationFeatures(
        toGamificationFeatures(readCachedFeatures(), false)
      )
    );
  }, [dispatch]);

  useEffect(() => {
    let cancelled = false;
    loadFeatures(userId ?? null)
      .then((features) => {
        if (cancelled) return;
        dispatch(
          setGamificationFeatures(toGamificationFeatures(features, true))
        );
      })
      .catch((error) => logger.error("Failed to load features", error));
    return () => {
      cancelled = true;
    };
  }, [userId, dispatch]);
}

export function useGamificationProgressSync() {
  const dispatch = useAppDispatch();
  const userId = useAppSelector((state) => state.userDetails.userDetails?.id);
  const isEnabled = useAppSelector((state) => state.gamification.isEnabled);
  const { refreshProgress } = useGamificationProgress();

  useEffect(() => {
    if (!userId || !isEnabled) {
      dispatch(setGamificationProgress(null));
      return;
    }

    void refreshProgress();
    const interval = setInterval(
      () => void refreshProgress(),
      PROGRESS_REFRESH_INTERVAL_MS
    );

    return () => clearInterval(interval);
  }, [userId, isEnabled, refreshProgress, dispatch]);

  useEffect(() => {
    if (!userId || !isEnabled) return;

    let timeout: ReturnType<typeof setTimeout> | undefined;
    const unsubscribe = bridge.onGameSessionSynced(() => {
      clearTimeout(timeout);
      timeout = setTimeout(
        () => void refreshProgress(),
        SESSION_SYNC_REFRESH_DELAY_MS
      );
    });

    return () => {
      clearTimeout(timeout);
      unsubscribe();
    };
  }, [userId, isEnabled, refreshProgress]);
}
