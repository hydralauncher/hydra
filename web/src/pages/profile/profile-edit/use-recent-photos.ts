import { useContext, useEffect, useState } from "react";
import { userProfileContext } from "@renderer/context";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";

export interface RecentPhoto {
  url: string;
  isCurrent: boolean;
}

interface LoadedPhotos {
  key: string;
  photos: RecentPhoto[];
}

const CACHE_TTL_MS = 60_000;

let cached: { key: string; at: number; photos: Promise<RecentPhoto[]> } | null =
  null;

const loadRecentPhotos = (key: string) => {
  if (cached?.key === key && Date.now() - cached.at < CACHE_TTL_MS) {
    return cached.photos;
  }
  const photos = bridge.hydraApi
    .get<{ photos: RecentPhoto[] }>("/profile/recent-photos")
    .then((response) => response.photos);
  const entry = { key, at: Date.now(), photos };
  cached = entry;
  photos.catch(() => {
    if (cached === entry) cached = null;
  });
  return photos;
};

export function useRecentPhotos(enabled: boolean): RecentPhoto[] | null {
  const { userProfile } = useContext(userProfileContext);
  const userId = userProfile?.id;
  const savedUrl = userProfile?.profileImageUrl ?? null;
  const key = `${userId}:${savedUrl}`;
  const [loaded, setLoaded] = useState<LoadedPhotos | null>(null);

  useEffect(() => {
    if (!userId || !enabled) return undefined;
    let cancelled = false;
    const show = (photos: RecentPhoto[]) => {
      if (!cancelled) setLoaded({ key, photos });
    };
    loadRecentPhotos(key)
      .then(show)
      .catch((error) => {
        logger.error("Failed to load recent photos", error);
        show(savedUrl ? [{ url: savedUrl, isCurrent: true }] : []);
      });
    return () => {
      cancelled = true;
    };
  }, [enabled, key, savedUrl, userId]);

  return loaded?.key === key ? loaded.photos : null;
}
