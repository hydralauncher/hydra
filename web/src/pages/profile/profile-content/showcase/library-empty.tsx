import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import cn from "classnames";
import { Compass } from "lucide-react";
import { Button } from "@renderer/components";
import "./library-empty.scss";

const GHOST_COVERS = [
  1245620, 367520, 504230, 1145360, 2379780, 1174180, 413150, 814380, 268910,
  292030,
];
const CLEARER_COVERS = new Set([1, 4, 7]);
const CHIP_WIDTHS = [96, 110, 92, 104];
const TITLE_WIDTHS = [72, 58, 80, 64, 70, 54, 76, 62, 68, 60];
const STATS_WIDTHS = [40, 46, 34, 42, 38, 48, 36, 44, 30, 40];
const PULSE_STEP_SECONDS = 0.12;

const getCoverUrl = (steamId: number) =>
  `https://cdn.cloudflare.steamstatic.com/steam/apps/${steamId}/library_600x900.jpg`;

interface LibraryEmptyProps {
  isMe: boolean;
  displayName: string;
}

export function LibraryEmpty({
  isMe,
  displayName,
}: Readonly<LibraryEmptyProps>) {
  const { t } = useTranslation("user_profile");
  const navigate = useNavigate();

  return (
    <div className="library-empty">
      <div className="library-empty__ghost" aria-hidden="true">
        <div className="library-empty__bars">
          <span className="library-empty__shape library-empty__shape--search" />
          <span className="library-empty__shape library-empty__shape--filters" />
          <span className="library-empty__shape library-empty__shape--sort" />
        </div>
        <div className="library-empty__chips">
          {CHIP_WIDTHS.map((width) => (
            <span
              key={width}
              className="library-empty__chip"
              style={{ width }}
            />
          ))}
        </div>
        <div className="library-empty__covers">
          {GHOST_COVERS.map((steamId, index) => (
            <div key={steamId} className="library-empty__item">
              <span
                className={cn("library-empty__cover", {
                  "library-empty__cover--clearer": CLEARER_COVERS.has(index),
                })}
                style={{
                  backgroundImage: `url("${getCoverUrl(steamId)}")`,
                  animationDelay: `${index * PULSE_STEP_SECONDS}s`,
                }}
              >
                <span className="library-empty__progress">
                  <span className="library-empty__bar" />
                  <span className="library-empty__percent" />
                </span>
              </span>
              <span
                className="library-empty__line"
                style={{ width: `${TITLE_WIDTHS[index]}%` }}
              />
              <span
                className="library-empty__line library-empty__line--short"
                style={{ width: `${STATS_WIDTHS[index]}%` }}
              />
            </div>
          ))}
        </div>
      </div>

      <div className="library-empty__card">
        <span className="library-empty__icon">
          <Compass size={22} strokeWidth={1.8} />
        </span>
        <h3 className="library-empty__title">
          {t(isMe ? "library_empty_title" : "library_empty_visitor_title")}
        </h3>
        <p className="library-empty__text">
          {isMe
            ? t("library_empty_text")
            : t("library_empty_visitor_text", { name: displayName })}
        </p>
        {isMe && (
          <Button
            className="library-empty__button"
            data-track="profile_library_discover"
            onClick={() => navigate("/catalogue")}
          >
            <Compass size={16} />
            {t("library_empty_action")}
          </Button>
        )}
      </div>
    </div>
  );
}
