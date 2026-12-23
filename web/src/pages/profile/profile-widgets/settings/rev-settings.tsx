import { allowedOptions } from "../layout/layout-rules";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { CheckIcon, CommentIcon, SearchIcon } from "@primer/octicons-react";
import cn from "classnames";
import { useDate } from "@renderer/hooks";
import { readRevSettings } from "../widgets/rev-settings-model";
import { ReviewStars } from "../widgets/review-stars";
import { reviewText, useUserReviews } from "../widgets/use-user-reviews";
import { ListEmpty, SearchEmpty } from "./list-empty";
import { Segmented, SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";
import "./game-picker.scss";
import "./rev-settings.scss";

export function RevSettings({
  settings,
  onChange,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const { formatDistance } = useDate();
  const reviews = useUserReviews();
  const config = readRevSettings(settings);
  const [query, setQuery] = useState("");
  const needle = query.trim().toLowerCase();
  const selectedId = config.reviewId ?? reviews?.[0]?.id ?? null;

  const rows = useMemo(
    () =>
      (reviews ?? [])
        .map((review) => ({ review, text: reviewText(review.reviewHtml) }))
        .filter(
          ({ review, text }) =>
            !needle ||
            review.game.title.toLowerCase().includes(needle) ||
            text.toLowerCase().includes(needle)
        ),
    [needle, reviews]
  );

  if (reviews?.length === 0) {
    return (
      <ListEmpty
        icon={CommentIcon}
        title={t("widget_rev_empty_title")}
        text={t("widget_rev_empty_text")}
      />
    );
  }

  return (
    <>
      <SettingField
        label={t("widget_rev_name")}
        hint={t("widget_rev_pick_hint")}
      >
        <label className="game-picker__search">
          <SearchIcon size={16} />
          <input
            type="search"
            spellCheck={false}
            value={query}
            placeholder={t("widget_rev_search")}
            aria-label={t("widget_rev_search")}
            onChange={(event) => setQuery(event.target.value)}
          />
        </label>
        {needle && rows.length === 0 && (
          <SearchEmpty query={query} onClear={() => setQuery("")} />
        )}
        <div className="review-list" role="listbox">
          {rows.map(({ review, text }) => {
            const isOn = review.id === selectedId;
            return (
              <button
                key={review.id}
                type="button"
                role="option"
                aria-selected={isOn}
                className={cn("review-list__row", {
                  "review-list__row--on": isOn,
                })}
                onClick={() => onChange({ reviewId: review.id })}
              >
                <img
                  className="review-list__icon"
                  src={review.game.iconUrl}
                  alt=""
                />
                <span className="review-list__text">
                  <span className="review-list__head">
                    <b>{review.game.title}</b>
                    <ReviewStars
                      score={review.score}
                      label={t("widget_rev_stars", { count: review.score })}
                    />
                  </span>
                  <span className="review-list__snippet">{text}</span>
                  <span className="review-list__meta">
                    {t("widget_rev_meta", {
                      ago: formatDistance(review.createdAt, new Date(), {
                        addSuffix: true,
                      }),
                      count: review.upvotes,
                    })}
                  </span>
                </span>
                {isOn && <CheckIcon size={16} className="game-picker__check" />}
              </button>
            );
          })}
        </div>
      </SettingField>

      <SettingField label={t("widget_rev_background")}>
        <Segmented
          label={t("widget_rev_background")}
          value={config.look}
          onChange={(look) => onChange({ look })}
          options={allowedOptions("rev", "look", [
            { value: "art", label: t("widget_rev_look_art") },
            { value: "plain", label: t("widget_rev_look_plain") },
          ])}
        />
      </SettingField>
    </>
  );
}
