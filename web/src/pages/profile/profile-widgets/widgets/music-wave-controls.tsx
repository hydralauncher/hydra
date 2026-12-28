import { useTranslation } from "react-i18next";
import type { MusicTrack } from "./itunes-api";
import { MuteButton, PlayButton, clock } from "./music-controls";
import { MusicWave } from "./music-wave";
import { usePreview } from "./preview-player";

export function MusicWaveControls({ track }: Readonly<{ track: MusicTrack }>) {
  const { t } = useTranslation("user_profile");
  const { elapsed, duration, hasFailed } = usePreview(track.id);

  return (
    <>
      <MuteButton />
      <PlayButton track={track} look="wave" />
      <MusicWave track={track} />
      <div className="music__times">
        {hasFailed ? (
          <span className="music__failed" role="status">
            {t("widget_music_play_failed")}
          </span>
        ) : (
          <>
            <span className="music__time">{clock(elapsed)}</span>
            <span className="music__time">{clock(duration)}</span>
          </>
        )}
      </div>
    </>
  );
}
