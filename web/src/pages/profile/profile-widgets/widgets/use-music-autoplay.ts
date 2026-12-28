import { useContext, useEffect, type RefObject } from "react";
import { logger } from "@renderer/logger";
import type { MusicTrack } from "./itunes-api";
import { wakeAudio } from "./preview-audio";
import { isPreviewPlaying, playPreview } from "./preview-player";
import { currentVolume } from "./preview-volume";
import { ProfileVisitContext } from "./profile-visit";

interface AutoplayOptions {
  track: MusicTrack | null;
  isEnabled: boolean;
  isEditing: boolean;
  isRecord: boolean;
  widgetRef: RefObject<HTMLElement | null>;
}

/**
 * Plays the song once per visit. Browsers block sound until the visitor clicks
 * or presses a key on the site, so a blocked song starts on the first of those.
 */
export function useMusicAutoplay({
  track,
  isEnabled,
  isEditing,
  isRecord,
  widgetRef,
}: AutoplayOptions) {
  const visit = useContext(ProfileVisitContext);

  useEffect(() => {
    if (!visit) return undefined;
    if (isEditing) visit.isAutoplayDone = true;
    if (!track || !isEnabled || visit.isAutoplayDone) return undefined;

    const listening = new AbortController();
    const { signal } = listening;

    const attempt = () => {
      if (document.hidden) return;
      wakeAudio(currentVolume())
        .then(() => {
          if (signal.aborted || visit.isAutoplayDone || document.hidden) return;
          visit.isAutoplayDone = true;
          listening.abort();
          if (!isPreviewPlaying()) playPreview(track, { isRecord });
        })
        .catch((error) => logger.error(error));
    };

    const onGesture = (event: Event) => {
      const isOnWidget =
        event.target instanceof Node &&
        widgetRef.current?.contains(event.target);
      if (!isOnWidget) {
        attempt();
        return;
      }
      // The visitor is using the player, so it is theirs from here on.
      visit.isAutoplayDone = true;
      listening.abort();
    };

    const options = { capture: true, signal };
    document.addEventListener("click", onGesture, options);
    document.addEventListener("keydown", onGesture, options);
    document.addEventListener("visibilitychange", attempt, { signal });
    attempt();
    return () => listening.abort();
  }, [visit, track, isEnabled, isEditing, isRecord, widgetRef]);
}
