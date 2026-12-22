import { useEffect, useState } from "react";
import { logger } from "@renderer/logger";
import { lookupTrack, type MusicTrack } from "./itunes-api";

type TrackState =
  | { status: "loading" | "failed" }
  | { status: "ready"; track: MusicTrack | null };

export function useMusicTrack(trackId: string | null) {
  const [loaded, setLoaded] = useState<{
    id: string;
    state: TrackState;
  } | null>(null);

  useEffect(() => {
    if (!trackId) return undefined;
    let cancelled = false;
    const finish = (state: TrackState) => {
      if (!cancelled) setLoaded({ id: trackId, state });
    };
    lookupTrack(trackId)
      .then((track) => finish({ status: "ready", track }))
      .catch((error) => {
        logger.error(error);
        finish({ status: "failed" });
      });
    return () => {
      cancelled = true;
    };
  }, [trackId]);

  const state: TrackState =
    loaded && loaded.id === trackId ? loaded.state : { status: "loading" };
  return state;
}
