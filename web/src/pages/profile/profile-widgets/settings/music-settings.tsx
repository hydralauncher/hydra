import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  AlertIcon,
  CheckIcon,
  SearchIcon,
  XIcon,
} from "@primer/octicons-react";
import cn from "classnames";
import { allowedOptions } from "../layout/layout-rules";
import { itunesStoreUrl, type MusicTrack } from "../widgets/itunes-api";
import { ItunesBadge } from "../widgets/itunes-badge";
import {
  hasMusicSetting,
  readMusicSettings,
} from "../widgets/music-settings-model";
import { PlayGlyph } from "../widgets/play-glyph";
import {
  stopPreview,
  togglePreview,
  usePlayingTrackId,
  usePreview,
} from "../widgets/preview-player";
import { useMusicTrack } from "../widgets/use-music-track";
import { ListEmpty, SearchEmpty } from "./list-empty";
import { CheckRow, Segmented, SettingField } from "./setting-controls";
import { readRecentTracks, rememberTrack } from "./recent-tracks";
import type { WidgetSettingsProps } from "./settings-props";
import { useTrackSearch } from "./use-track-search";
import "./game-picker.scss";
import "./music-settings.scss";

const SKELETON_ROWS = [0, 1, 2, 3, 4];

interface TrackRowProps {
  track: MusicTrack;
  isOn: boolean;
  onPick: (track: MusicTrack) => void;
}

function TrackRow({ track, isOn, onPick }: Readonly<TrackRowProps>) {
  const { t } = useTranslation("user_profile");
  const { isPlaying, hasFailed } = usePreview(track.id);

  return (
    <li className={cn("track-row", { "track-row--on": isOn })}>
      <button
        type="button"
        className="track-row__pick"
        aria-pressed={isOn}
        onClick={() => onPick(track)}
      >
        <span className="track-row__art">
          {track.artworkUrl && (
            <img key={track.id} src={track.artworkUrl} alt="" />
          )}
        </span>
        <span className="track-row__text">
          <b>{track.title}</b>
          <span>
            {hasFailed
              ? t("widget_music_play_failed")
              : [track.artist, track.album].filter(Boolean).join(" · ")}
          </span>
        </span>
        {isOn && <CheckIcon size={16} className="track-row__check" />}
      </button>
      <button
        type="button"
        className={cn("track-row__play", {
          "track-row__play--on": isPlaying,
        })}
        aria-label={t(isPlaying ? "widget_music_pause" : "widget_music_play", {
          title: track.title,
        })}
        onClick={() => togglePreview(track)}
      >
        <PlayGlyph isPlaying={isPlaying} />
      </button>
    </li>
  );
}

const MAX_QUERY_LENGTH = 100;

export function MusicSettings({
  settings,
  onChange,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const { trackId, look, autoplay } = readMusicSettings(settings);
  const current = useMusicTrack(trackId);
  const [query, setQuery] = useState("");
  const [recent, setRecent] = useState(readRecentTracks);
  const { search, retry } = useTrackSearch(query);

  const inputRef = useRef<HTMLInputElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    scrollRef.current?.scrollTo({ top: 0 });
  }, [query]);

  const clear = () => {
    setQuery("");
    inputRef.current?.focus();
  };

  const pickedRef = useRef(trackId);
  pickedRef.current = trackId;
  useEffect(
    () => () => stopPreview((playing) => playing !== pickedRef.current),
    []
  );

  const pick = (track: MusicTrack) => {
    setRecent(rememberTrack(track));
    onChange({ trackId: track.id });
  };

  const renderRows = (tracks: readonly MusicTrack[], label: string) => (
    <ul className="track-list" aria-label={label}>
      {tracks.map((track) => (
        <TrackRow
          key={track.id}
          track={track}
          isOn={track.id === trackId}
          onPick={pick}
        />
      ))}
    </ul>
  );

  const picked = current.status === "ready" ? current.track : null;
  const others = recent.filter((track) => track.id !== trackId);

  const isIdle = search.status === "idle";

  // Apple allows one badge per layout, and the widget shows it once it has a song.
  const hasWidgetBadge =
    trackId !== null && (current.status === "loading" || picked !== null);

  const playingId = usePlayingTrackId();
  const found = search.status === "ready" ? search.tracks : [];
  const shown = isIdle ? [...(picked ? [picked] : []), ...others] : found;
  const promoted =
    shown.find((track) => track.id === playingId) ??
    shown.find((track) => track.id === trackId) ??
    shown[0];

  return (
    <div className="music-picker">
      <label className="game-picker__search">
        <SearchIcon size={16} />
        <input
          ref={inputRef}
          type="search"
          spellCheck={false}
          value={query}
          maxLength={MAX_QUERY_LENGTH}
          placeholder={t("widget_music_search")}
          aria-label={t("widget_music_search")}
          onChange={(event) => setQuery(event.target.value)}
        />
        {query && (
          <button
            type="button"
            className="music-picker__clear"
            aria-label={t("widget_empty_search_clear")}
            onClick={clear}
          >
            <XIcon size={16} />
          </button>
        )}
      </label>

      <div className="music-picker__scroll" ref={scrollRef}>
        {isIdle && (hasMusicSetting("look") || hasMusicSetting("autoplay")) && (
          <div className="music-picker__options">
            {hasMusicSetting("look") && (
              <SettingField label={t("widget_setting_look")}>
                <Segmented
                  label={t("widget_setting_look")}
                  value={look}
                  onChange={(next) => onChange({ look: next })}
                  options={allowedOptions("music", "look", [
                    {
                      value: "record",
                      label: t("widget_look_record"),
                      glyph: "setting-glyph--music-record",
                    },
                    {
                      value: "wave",
                      label: t("widget_look_wave"),
                      glyph: "setting-glyph--music-wave",
                    },
                  ])}
                />
              </SettingField>
            )}
            {hasMusicSetting("autoplay") && (
              <div>
                <CheckRow
                  label={t("widget_music_autoplay")}
                  checked={autoplay}
                  onChange={(next) => onChange({ autoplay: next })}
                />
                <p className="widget-settings__hint">
                  {t("widget_music_autoplay_hint")}
                </p>
              </div>
            )}
          </div>
        )}

        {isIdle && picked && (
          <section>
            <h3 className="music-picker__label">{t("widget_music_song")}</h3>
            {renderRows([picked], t("widget_music_song"))}
          </section>
        )}

        {isIdle && others.length > 0 && (
          <section>
            <h3 className="music-picker__label">{t("widget_music_recent")}</h3>
            {renderRows(others, t("widget_music_recent"))}
          </section>
        )}

        {isIdle && !trackId && others.length === 0 && (
          <ListEmpty
            icon={SearchIcon}
            title={t("widget_music_start_title")}
            text={t("widget_music_start_text")}
          />
        )}

        {search.status === "loading" && (
          <div
            className="track-list"
            role="status"
            aria-label={t("widget_music_searching")}
          >
            {SKELETON_ROWS.map((row) => (
              <span key={row} className="track-row track-row--skeleton">
                <i />
                <span />
              </span>
            ))}
          </div>
        )}

        {search.status === "ready" &&
          (search.tracks.length > 0 ? (
            renderRows(search.tracks, t("widget_music_results"))
          ) : (
            <SearchEmpty query={query} onClear={clear} />
          ))}

        {(search.status === "busy" || search.status === "failed") && (
          <ListEmpty
            icon={AlertIcon}
            title={t(`widget_music_${search.status}_title`)}
            text={t(`widget_music_${search.status}_text`)}
            action={{ label: t("widget_music_retry"), onClick: retry }}
          />
        )}
      </div>

      {promoted && (
        <div className="music-picker__store">
          {hasWidgetBadge ? (
            <p className="music-picker__credit">
              {t("widget_music_credit")}
              <a
                href={itunesStoreUrl(promoted)}
                target="_blank"
                rel="noreferrer"
              >
                {t("widget_music_get_on_itunes", { title: promoted.title })}
              </a>
            </p>
          ) : (
            <ItunesBadge track={promoted} credit={t("widget_music_credit")} />
          )}
        </div>
      )}
    </div>
  );
}
