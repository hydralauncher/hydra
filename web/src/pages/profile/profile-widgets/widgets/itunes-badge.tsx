import { useTranslation } from "react-i18next";
import badge from "@renderer/assets/get-it-on-itunes.svg?url";
import { itunesStoreUrl, type MusicTrack } from "./itunes-api";
import "./itunes-badge.scss";

interface ItunesBadgeProps {
  track: MusicTrack;
  credit: string;
  isLinked?: boolean;
}

/**
 * The store badge and credit Apple requires next to artwork and previews.
 * The badge is Apple's own file, which must not be restyled or translated.
 */
export function ItunesBadge({
  track,
  credit,
  isLinked = true,
}: Readonly<ItunesBadgeProps>) {
  const { t } = useTranslation("user_profile");
  const image = (
    <img
      src={badge}
      alt={t("widget_music_get_on_itunes", { title: track.title })}
      draggable={false}
    />
  );

  return (
    <div className="itunes-badge">
      {isLinked ? (
        <a
          className="itunes-badge__link"
          href={itunesStoreUrl(track)}
          target="_blank"
          rel="noreferrer"
        >
          {image}
        </a>
      ) : (
        <span className="itunes-badge__link">{image}</span>
      )}
      <span className="itunes-badge__credit">{credit}</span>
    </div>
  );
}
