import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  EyeClosedIcon,
  EyeIcon,
  SearchIcon,
  VerifiedIcon,
} from "@primer/octicons-react";
import type { Badge } from "@types";
import { BADGES_SHOWN_MAX } from "../widgets/badges-settings-model";
import { useEarnedBadges } from "../widgets/use-earned-badges";
import { ListEmpty, SearchEmpty } from "./list-empty";
import { SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";
import { SortableList } from "./sortable-list";
import "./game-picker.scss";
import "./badges-settings.scss";

const badgeName = (badge: Badge) => badge.name;

export function BadgesSettings({
  settings,
  onChange,
  say,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const { shown, hidden } = useEarnedBadges(settings);
  const [query, setQuery] = useState("");
  const needle = query.trim().toLowerCase();
  const isFull = shown.length >= BADGES_SHOWN_MAX;

  const save = (next: Badge[]) => {
    const visible = new Set(next);
    onChange({
      order: next.map(badgeName),
      hidden: [...shown, ...hidden]
        .filter((badge) => !visible.has(badge))
        .map(badgeName),
    });
  };

  const toggle = (badge: Badge) => {
    if (shown.includes(badge)) {
      if (shown.length === 1) return say(t("widget_badges_keep_one"));
      return save(shown.filter((item) => item !== badge));
    }
    if (isFull) {
      return say(t("widget_badges_full", { max: BADGES_SHOWN_MAX }));
    }
    save([...shown, badge]);
  };

  const matches = (badge: Badge) =>
    !needle ||
    `${badge.title} ${badge.description}`.toLowerCase().includes(needle);
  const rows = [...shown, ...hidden].filter(matches);

  if (shown.length + hidden.length === 0) {
    return (
      <ListEmpty
        icon={VerifiedIcon}
        title={t("widget_badges_empty_title")}
        text={t("widget_badges_empty_text")}
      />
    );
  }

  return (
    <SettingField
      label={t("widget_badges_name")}
      count={t("widget_badges_count", {
        count: shown.length,
        max: BADGES_SHOWN_MAX,
      })}
      hint={t("widget_badges_hint")}
    >
      <label className="game-picker__search">
        <SearchIcon size={16} />
        <input
          type="text"
          value={query}
          placeholder={t("widget_badges_search")}
          aria-label={t("widget_badges_search")}
          onChange={(event) => setQuery(event.target.value)}
        />
      </label>
      {rows.length === 0 ? (
        <SearchEmpty query={query} onClear={() => setQuery("")} />
      ) : (
        <SortableList
          items={rows}
          getKey={badgeName}
          onReorder={save}
          isHidden={(badge) => !shown.includes(badge)}
          isLocked={Boolean(needle)}
          numberOf={(badge) => shown.indexOf(badge) + 1}
          rowClassName={(badge) =>
            isFull && !shown.includes(badge)
              ? "sortable-list__row--full"
              : undefined
          }
        >
          {(badge) => {
            const isShown = shown.includes(badge);
            const label = t(
              isShown ? "widget_badges_hide" : "widget_badges_show",
              {
                name: badge.title,
              }
            );
            return (
              <>
                <img
                  className="badge-order__icon"
                  src={badge.badge.url}
                  alt=""
                />
                <span className="badge-order__text">
                  <b>{badge.title}</b>
                  <span>{badge.description}</span>
                </span>
                <button
                  type="button"
                  className="sortable-list__eye"
                  aria-pressed={isShown}
                  aria-label={label}
                  title={label}
                  onClick={() => toggle(badge)}
                >
                  {isShown ? (
                    <EyeIcon size={16} />
                  ) : (
                    <EyeClosedIcon size={16} />
                  )}
                </button>
              </>
            );
          }}
        </SortableList>
      )}
    </SettingField>
  );
}
