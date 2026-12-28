import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { setGamificationCoins } from "@renderer/features";
import { useAppDispatch, useGamificationProgress } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import { HydraApiError } from "@renderer/platform/hydra-api";
import type {
  EquipFrameResponse,
  FramePurchaseResponse,
  ShopFrame,
  ShopFrameCollection,
  ShopFramesResponse,
} from "@types";

export type PurchaseOutcome = "bought" | "short" | "unavailable" | "failed";
export type EquipOutcome = "equipped" | "removed" | "unavailable" | "failed";

const INSUFFICIENT_COINS = "gamification/insufficient-coins";
const GONE_CODES = new Set([
  "gamification/frame-not-found",
  "gamification/frame-unavailable",
  "gamification/frame-not-owned",
]);

const codeOf = (error: unknown) =>
  error instanceof HydraApiError ? error.message : "";

export type LoadStatus = "loading" | "failed" | "ready";

export function useShopFrames() {
  const { i18n } = useTranslation();
  const dispatch = useAppDispatch();
  const { refreshProgress } = useGamificationProgress();
  const [collections, setCollections] = useState<ShopFrameCollection[]>([]);
  const [status, setStatus] = useState<LoadStatus>("loading");
  const requestRef = useRef(0);
  const language = i18n.language;

  const load = useCallback(async () => {
    const request = ++requestRef.current;
    try {
      const response = await bridge.hydraApi.get<ShopFramesResponse>(
        `/shop/frames?locale=${encodeURIComponent(language)}`
      );
      if (request !== requestRef.current) return;
      setCollections(response.collections);
      setStatus("ready");
    } catch (error) {
      if (request !== requestRef.current) return;
      logger.error("Failed to load the shop frames", error);
      setStatus((current) => (current === "ready" ? current : "failed"));
    }
  }, [language]);

  useEffect(() => {
    void load();
    return () => {
      requestRef.current += 1;
    };
  }, [load]);

  const retry = useCallback(() => {
    setStatus("loading");
    void load();
  }, [load]);

  const updateFrames = useCallback(
    (update: (frame: ShopFrame) => ShopFrame) =>
      setCollections((current) =>
        current.map((collection) => ({
          ...collection,
          frames: collection.frames.map(update),
        }))
      ),
    []
  );

  const purchase = useCallback(
    async (key: string): Promise<PurchaseOutcome> => {
      try {
        const { coins } = await bridge.hydraApi.post<FramePurchaseResponse>(
          `/shop/frames/${encodeURIComponent(key)}/purchase`
        );
        dispatch(setGamificationCoins(coins));
        updateFrames((frame) =>
          frame.key === key ? { ...frame, isOwned: true } : frame
        );
        return "bought";
      } catch (error) {
        const code = codeOf(error);
        if (code === INSUFFICIENT_COINS) {
          await refreshProgress();
          return "short";
        }
        logger.error("Failed to buy a frame", error);
        if (!GONE_CODES.has(code)) return "failed";
        await load();
        return "unavailable";
      }
    },
    [dispatch, load, refreshProgress, updateFrames]
  );

  const equip = useCallback(
    async (key: string | null): Promise<EquipOutcome> => {
      try {
        const { equippedFrameKey } =
          await bridge.hydraApi.put<EquipFrameResponse>("/profile/frame", {
            data: { frameKey: key },
          });
        updateFrames((frame) => ({
          ...frame,
          isEquipped: frame.key === equippedFrameKey,
        }));
        return key ? "equipped" : "removed";
      } catch (error) {
        logger.error("Failed to equip a frame", error);
        if (!GONE_CODES.has(codeOf(error))) return "failed";
        await load();
        return "unavailable";
      }
    },
    [load, updateFrames]
  );

  return { collections, status, retry, purchase, equip };
}
