import { useContext, useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import { userProfileContext } from "@renderer/context";
import { useTip, whenClamped } from "../tooltip/use-tip";
import { ItunesBadge } from "./itunes-badge";
import { itunesStoreUrl, largeArtwork, type MusicTrack } from "./itunes-api";
import { MarqueeText } from "./marquee-text";
import { MusicControls } from "./music-controls";
import { readMusicSettings } from "./music-settings-model";
import { MusicWaveControls } from "./music-wave-controls";
import { setPreviewRecord, stopPreview, usePreview } from "./preview-player";
import { useMusicAutoplay } from "./use-music-autoplay";
import { useMusicTrack } from "./use-music-track";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";
import "./widget-text.scss";
import "./music-widget.scss";
import "./music-wave.scss";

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
  const { trackId, look, autoplay } = readMusicSettings(settings);
  const loaded = useMusicTrack(trackId);
  const player = usePreview(trackId);
  const track = loaded.status === "ready" ? loaded.track : null;
  const widgetRef = useRef<HTMLDivElement>(null);
  const isWave = look === "wave";

  useMusicAutoplay({
    track,
    isEnabled: autoplay,
    isEditing,
    isRecord: !isWave,
    widgetRef,
  });

  useEffect(
    () => () => stopPreview((playing) => playing === trackId),
    [trackId]
  );

  const lastLook = useRef(look);
  useEffect(() => {
    if (lastLook.current === look) return;
    lastLook.current = look;
    if (trackId) setPreviewRecord(trackId, look === "record");
  }, [look, trackId]);

  const label = t("widget_music_name");

  if (!trackId) {
    return (
      <WidgetEmpty
        label={label}
        text={t(isMe ? "widget_music_empty_own" : "widget_music_empty")}
      />
    );
  }

  if (loaded.status !== "loading" && !track) {
    return <WidgetEmpty label={label} text={t("widget_music_unavailable")} />;
  }

  const byline = track
    ? [track.artist, albumLabel(track)].filter(Boolean).join(" · ")
    : "";

  const titleTip = tip(whenClamped(track?.title ?? ""));

  return (
    <div
      ref={widgetRef}
      className={cn("music", {
        "music--wave": isWave,
        "music--tall": size.h > 1,
        "music--playing": player.isPlaying,
        "music--loading": !track,
      })}
      aria-busy={!track}
    >
      <div
        className="music__body"
        data-under-bar={size.h > 1 ? undefined : "room"}
      >
        <div className="music__deck">
          {!isWave && <div className="music__record" aria-hidden />}
          {track?.artworkUrl && (
            <img
              key={track.id}
              className="music__sleeve"
              src={largeArtwork(track.artworkUrl)}
              style={{ backgroundImage: `url("${track.artworkUrl}")` }}
              alt=""
              draggable={false}
            />
          )}
        </div>
        {track && (
          <>
            <div className="music__text">
              {isEditing ? (
                <span className="music__title" {...titleTip}>
                  <MarqueeText isRunning={player.isPlaying}>
                    {track.title}
                  </MarqueeText>
                </span>
              ) : (
                <a
                  className="music__title"
                  href={itunesStoreUrl(track)}
                  target="_blank"
                  rel="noreferrer"
                  {...titleTip}
                >
                  <MarqueeText isRunning={player.isPlaying}>
                    {track.title}
                  </MarqueeText>
                </a>
              )}
              <span className="music__byline" {...tip(whenClamped(byline))}>
                <MarqueeText isRunning={player.isPlaying}>{byline}</MarqueeText>
              </span>
            </div>
            {isWave ? (
              <MusicWaveControls track={track} />
            ) : (
              <MusicControls track={track} />
            )}
            <div className="music__store">
              <ItunesBadge
                track={track}
                credit={t("widget_music_credit_song")}
                isLinked={!isEditing}
              />
            </div>
          </>
        )}
      </div>
    </div>
  );
}
