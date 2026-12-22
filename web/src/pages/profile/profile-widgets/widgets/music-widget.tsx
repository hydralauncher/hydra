import { useContext, useEffect } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import { userProfileContext } from "@renderer/context";
import { useTip, whenClamped } from "../tooltip/use-tip";
import { largeArtwork, type MusicTrack } from "./itunes-api";
import { MusicControls } from "./music-controls";
import { readMusicSettings } from "./music-settings-model";
import { stopPreview, usePreview } from "./preview-player";
import { useMusicTrack } from "./use-music-track";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";
import "./widget-text.scss";
import "./music-widget.scss";

const albumLabel = ({ title, album }: MusicTrack) => {
  const name = album
    .replace(/\s*[([][^)\]]*(?:soundtrack|\bost\b)[^)\]]*[)\]]\s*$/i, "")
    .replace(/\s*[:-]\s*(?:original|official)\s+(?:game\s+)?soundtrack$/i, "")
    .replace(/\s+-\s+(?:single|ep)$/i, "");
  return name === title ? "" : name;
};

export function MusicWidget({
  settings,
  size,
  isEditing,
}: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const { isMe } = useContext(userProfileContext);
  const tip = useTip();
  const { trackId } = readMusicSettings(settings);
  const loaded = useMusicTrack(trackId);
  const player = usePreview(trackId);

  useEffect(
    () => () => stopPreview((playing) => playing === trackId),
    [trackId]
  );

  const label = t("widget_music_name");

  if (!trackId) {
    return (
      <WidgetEmpty
        label={label}
        text={t(isMe ? "widget_music_empty_own" : "widget_music_empty")}
      />
    );
  }

  const track = loaded.status === "ready" ? loaded.track : null;

  if (loaded.status !== "loading" && !track) {
    return <WidgetEmpty label={label} text={t("widget_music_unavailable")} />;
  }

  const byline = track
    ? [track.artist, albumLabel(track)].filter(Boolean).join(" · ")
    : "";

  return (
    <div
      className={cn("music", {
        "music--small": size.w === 1 && size.h === 1,
        "music--tall": size.h > 1,
        "music--playing": player.isPlaying,
        "music--loading": !track,
      })}
      aria-busy={!track}
    >
      {track?.artworkUrl && (
        <img
          key={track.id}
          className="music__backdrop"
          src={track.artworkUrl}
          alt=""
          aria-hidden
          draggable={false}
        />
      )}
      <div className="music__deck" aria-hidden>
        <div className="music__record">
          {track?.artworkUrl && (
            <img
              key={track.id}
              src={largeArtwork(track.artworkUrl)}
              style={{ backgroundImage: `url("${track.artworkUrl}")` }}
              alt=""
              draggable={false}
            />
          )}
        </div>
        <svg className="music__arm" viewBox="0 0 24 88">
          <circle cx="15" cy="8" r="7" />
          <path d="M15 8 L10 58 L14 74" />
          <rect x="10.5" y="72" width="8" height="13" rx="1.5" />
        </svg>
      </div>
      {track && (
        <div className="music__info">
          <span className="music__eyebrow">
            {t(
              player.isPlaying
                ? "widget_music_now_playing"
                : "widget_music_on_repeat"
            )}
          </span>
          {track.storeUrl && !isEditing ? (
            <a
              className="music__title"
              href={track.storeUrl}
              target="_blank"
              rel="noreferrer"
              {...tip(whenClamped(track.title))}
            >
              {track.title}
            </a>
          ) : (
            <span className="music__title" {...tip(whenClamped(track.title))}>
              {track.title}
            </span>
          )}
          <span className="music__byline" {...tip(whenClamped(byline))}>
            {byline}
          </span>
          <MusicControls track={track} />
        </div>
      )}
    </div>
  );
}
