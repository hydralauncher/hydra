import { useEffect, useState } from "react";
import { useUserDetails } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import type { ArtworkItem } from "@types";
import { hasLayoutRules } from "../layout/layout-rules";
import { readArtUrl, type GameRef } from "./favgames-settings-model";

export type FavArtKind = "heroes" | "grids" | "icons";

export interface FavArtOption {
  id: number;
  url: string;
  thumb: string;
}

const FETCH_LIMIT = 24;
export const ART_OPTIONS_MAX = 6;

interface ArtworkResponse {
  data?: ArtworkItem[];
}

const isPlainHttpsUrl = (value: string) => {
  try {
    const url = new URL(value);
    return (
      url.protocol === "https:" && !url.username && !url.password && !url.port
    );
  } catch {
    return false;
  }
};

const isArtOption = (value: string) =>
  hasLayoutRules() ? readArtUrl(value) !== null : isPlainHttpsUrl(value);

const toOptions = (items: readonly ArtworkItem[]): FavArtOption[] =>
  items
    .filter((item) => typeof item.url === "string" && isArtOption(item.url))
    .slice(0, ART_OPTIONS_MAX)
    .map((item) => ({
      id: item.id,
      url: item.url,
      thumb: item.thumb || item.url,
    }));

export const loadGameArtwork = async (
  { shop, objectId }: Pick<GameRef, "shop" | "objectId">,
  kind: FavArtKind,
  limit: number
) => {
  const response = await bridge.hydraApi.get<ArtworkResponse>(
    `/games/${shop}/${encodeURIComponent(objectId)}/artwork/${kind}`,
    { needsAuth: true, params: { limit } }
  );
  return toOptions(response?.data ?? []);
};

export function useGameArtwork(
  game: GameRef | null,
  kind: FavArtKind,
  limit = FETCH_LIMIT
) {
  const { userDetails } = useUserDetails();
  const isSignedIn = Boolean(userDetails?.id);
  const shop = game?.shop;
  const objectId = game?.objectId;
  const [options, setOptions] = useState<FavArtOption[] | null>(null);

  useEffect(() => {
    setOptions(null);
    if (!shop || !objectId || !isSignedIn) {
      setOptions([]);
      return undefined;
    }
    let cancelled = false;
    loadGameArtwork({ shop, objectId }, kind, limit)
      .then((found) => {
        if (!cancelled) setOptions(found);
      })
      .catch((error) => {
        logger.error(error);
        if (!cancelled) setOptions([]);
      });
    return () => {
      cancelled = true;
    };
  }, [shop, objectId, kind, limit, isSignedIn]);

  return options;
}
