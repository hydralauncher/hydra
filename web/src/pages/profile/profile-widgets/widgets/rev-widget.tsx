import { useTranslation } from "react-i18next";
import {
  ClockIcon,
  ThumbsdownIcon,
  ThumbsupIcon,
} from "@primer/octicons-react";
import cn from "classnames";
import { useFormat } from "@renderer/hooks";
import { GameLink } from "./game-link";
import { gameCover, gameHero, gameKey } from "./game-art";
import { readRevSettings } from "./rev-settings-model";
import { ReviewStars } from "./review-stars";
import { seedGameOf, useSeedGames, useWidgetSeed } from "./overview-seed";
import { useProfileGames } from "./use-profile-games";
import { useElementSize } from "./use-element-size";
import { useTicker } from "./use-ticker";
import { reviewText, useUserReviews } from "./use-user-reviews";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";
import "./widget-text.scss";
import "./rev-widget.scss";

const HEAD = 40;
const FOOT = 18;
const GAPS = 20;
const LINE = 22;

export function RevWidget({
  widgetId,
  settings,
  isEditing,
}: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const reviews = useUserReviews(widgetId, settings);
  const seed = useWidgetSeed(widgetId, settings, "rev");
  const seedGames = useSeedGames();
  const [viewport, run] = useTicker<HTMLDivElement>();
  const [innerRef, box] = useElementSize<HTMLDivElement>();
  const config = readRevSettings(settings);
  const label = t("widget_rev_name");
  const review =
    reviews?.find((item) => item.id === config.reviewId) ?? reviews?.[0];
  const seededGame = review
    ? (seedGameOf(seedGames, seed?.game) ??
      seedGames?.[gameKey(review.game)] ??
      undefined)
    : undefined;
  const games = useProfileGames(
    !seed || (Boolean(review) && !seededGame && seed.game !== null)
  );

  if (reviews === null) return null;

  if (!review) {
    return (
      <div className="rev rev--empty">
        <WidgetEmpty label={label} text={t("widget_rev_empty")} />
      </div>
    );
  }

  const owned =
    seededGame ?? games.find((game) => gameKey(game) === gameKey(review.game));
  const background = config.look === "art" && owned ? gameHero(owned) : null;
  const cover = (owned && gameCover(owned)) || review.game.iconUrl;
  const textHeight = Math.max(
    44,
    Math.floor((box.height - HEAD - FOOT - GAPS) / LINE) * LINE
  );
  const text = reviewText(review.reviewHtml);
  const hours =
    review.playTimeInSeconds !== undefined
      ? t("widget_hours_short", {
          hours: formatNumber(Math.round(review.playTimeInSeconds / 3600)),
        })
      : null;

  return (
    <GameLink
      game={review.game}
      isEditing={isEditing}
      className={cn("rev", `rev--${config.look}`)}
    >
      {background && <img className="rev__bg" src={background} alt="" />}
      <div ref={innerRef} className="rev__inner">
        <div className="rev__head" data-under-bar>
          {cover && <img className="rev__cover" src={cover} alt="" />}
          <div className="rev__title">
            <b>{review.game.title}</b>
            <ReviewStars
              score={review.score}
              label={t("widget_rev_stars", { count: review.score })}
            />
          </div>
        </div>
        <div
          ref={viewport}
          className={cn("rev__viewport", { "rev__viewport--run": run })}
          style={
            {
              height: textHeight,
              "--distance": run ? `${run.distance}px` : undefined,
              "--duration": run ? `${run.seconds}s` : undefined,
            } as React.CSSProperties
          }
        >
          <div className="rev__track">
            <p>{text}</p>
            {run && <p aria-hidden>{text}</p>}
          </div>
        </div>
        <div className="rev__foot">
          {hours && (
            <span title={t("widget_rev_played")}>
              <ClockIcon size={14} />
              {hours}
            </span>
          )}
          <span title={t("widget_rev_helpful")}>
            <ThumbsupIcon size={14} />
            {formatNumber(review.upvotes)}
          </span>
          <span title={t("widget_rev_not_helpful")}>
            <ThumbsdownIcon size={14} />
            {formatNumber(review.downvotes)}
          </span>
        </div>
      </div>
    </GameLink>
  );
}
