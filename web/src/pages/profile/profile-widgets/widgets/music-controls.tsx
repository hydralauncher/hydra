import type { CSSProperties, SyntheticEvent } from "react";
import { useTranslation } from "react-i18next";
import { MuteIcon, UnmuteIcon } from "@primer/octicons-react";
import type { MusicTrack } from "./itunes-api";
import { PlayGlyph } from "./play-glyph";
import { togglePreview, usePreview } from "./preview-player";
import { setVolume, toggleMute, usePreviewVolume } from "./preview-volume";

const clock = (seconds: number) =>
  `0:${String(Math.floor(seconds)).padStart(2, "0")}`;

const PERCENT = 100;

const keepFromFrame = (event: SyntheticEvent) => event.stopPropagation();

export function MusicControls({ track }: Readonly<{ track: MusicTrack }>) {
  const { t } = useTranslation("user_profile");
  const player = usePreview(track.id);
  const { level, isMuted } = usePreviewVolume();
  const shownLevel = isMuted ? 0 : level;
  const progress = Math.min(1, player.elapsed / player.duration);

  return (
    <>
      <button
        type="button"
        className="music__play"
        data-under-bar
        aria-label={t(
          player.isPlaying ? "widget_music_pause" : "widget_music_play",
          { title: track.title }
        )}
        onPointerDown={keepFromFrame}
        onClick={(event) => {
          event.stopPropagation();
          togglePreview(track, { isRecord: true });
        }}
      >
        <PlayGlyph isPlaying={player.isPlaying} />
      </button>
      <div className="music__player">
        {player.hasFailed ? (
          <span className="music__failed" role="status">
            {t("widget_music_play_failed")}
          </span>
        ) : (
          <>
            <span
              className="music__bar"
              style={{ "--music-progress": progress } as CSSProperties}
            />
            <span className="music__time">{clock(player.elapsed)}</span>
          </>
        )}
        <div className="music__volume" onPointerDown={keepFromFrame}>
          <button
            type="button"
            className="music__icon"
            aria-label={t(
              isMuted ? "widget_music_unmute" : "widget_music_mute"
            )}
            title={t(isMuted ? "widget_music_unmute" : "widget_music_mute")}
            onClick={(event) => {
              event.stopPropagation();
              toggleMute();
            }}
          >
            {isMuted ? <MuteIcon size={16} /> : <UnmuteIcon size={16} />}
          </button>
          <input
            type="range"
            min={0}
            max={PERCENT}
            value={Math.round(shownLevel * PERCENT)}
            aria-label={t("widget_music_volume")}
            style={
              { "--music-level": `${shownLevel * PERCENT}%` } as CSSProperties
            }
            onClick={keepFromFrame}
            onKeyDown={keepFromFrame}
            onChange={(event) =>
              setVolume(Number(event.target.value) / PERCENT)
            }
          />
        </div>
      </div>
    </>
  );
}
