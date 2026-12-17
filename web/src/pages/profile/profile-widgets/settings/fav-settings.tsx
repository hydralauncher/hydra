import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { SearchIcon } from "@primer/octicons-react";
import cn from "classnames";
import { gameCardArt, gameKey } from "../widgets/game-art";
import { readFavSettings } from "../widgets/fav-settings-model";
import { useProfileGames } from "../widgets/use-profile-games";
import { Segmented, SettingField, Toggle } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";

type PickerTab = "recent" | "most";

const PICKER_LIMIT = 30;

export function FavSettings({
  settings,
  size,
  onChange,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const config = readFavSettings(settings);
  const games = useProfileGames();
  const [tab, setTab] = useState<PickerTab>("recent");
  const [query, setQuery] = useState("");
  const selectedKey = config.game ? gameKey(config.game) : null;

  const visible = useMemo(() => {
    const needle = query.trim().toLowerCase();
    const filtered = games.filter(
      (game) => !needle || game.title.toLowerCase().includes(needle)
    );
    const time = (value: Date | string | null) =>
      value ? new Date(value).getTime() : 0;
    const sorted =
      tab === "recent"
        ? filtered.sort(
            (a, b) => time(b.lastTimePlayed) - time(a.lastTimePlayed)
          )
        : filtered.sort((a, b) => b.playTimeInSeconds - a.playTimeInSeconds);
    return sorted.slice(0, PICKER_LIMIT);
  }, [games, query, tab]);

  return (
    <>
      <SettingField label={t("widget_setting_game")}>
        <label className="panel-search">
          <SearchIcon size={14} />
          <input
            type="text"
            value={query}
            placeholder={t("widget_search_games")}
            aria-label={t("widget_search_games")}
            onChange={(event) => setQuery(event.target.value)}
          />
        </label>
        <Segmented
          label={t("widget_setting_game")}
          value={tab}
          onChange={setTab}
          options={[
            { value: "recent", label: t("widget_tab_recent") },
            { value: "most", label: t("widget_tab_most") },
          ]}
        />
        <ul className="game-picker">
          {visible.length === 0 && (
            <li className="game-picker__empty">{t("widget_no_games")}</li>
          )}
          {visible.map((game) => {
            const key = gameKey(game);
            const art = gameCardArt(game);
            return (
              <li key={key}>
                <button
                  type="button"
                  className={cn("game-picker__item", {
                    "game-picker__item--selected": key === selectedKey,
                  })}
                  onClick={() =>
                    onChange({ shop: game.shop, objectId: game.objectId })
                  }
                >
                  {art ? (
                    <img src={art} alt="" loading="lazy" />
                  ) : (
                    <span className="game-picker__blank" />
                  )}
                  <span className="game-picker__title">{game.title}</span>
                </button>
              </li>
            );
          })}
        </ul>
      </SettingField>

      <SettingField label={t("widget_setting_style")}>
        <Segmented
          label={t("widget_setting_style")}
          value={config.style}
          onChange={(value) => onChange({ style: value })}
          options={[
            { value: "art", label: t("widget_style_art") },
            { value: "card", label: t("widget_style_card") },
          ]}
        />
      </SettingField>

      <SettingField label={t("widget_setting_title")}>
        <Segmented
          label={t("widget_setting_title")}
          value={config.title}
          onChange={(value) => onChange({ title: value })}
          options={[
            { value: "name", label: t("widget_title_name") },
            { value: "logo", label: t("widget_title_logo") },
          ]}
        />
      </SettingField>

      {size.w < size.h && (
        <SettingField label={t("widget_setting_art")}>
          <Segmented
            label={t("widget_setting_art")}
            value={config.art}
            onChange={(value) => onChange({ art: value })}
            options={[
              { value: "default", label: t("widget_art_default") },
              { value: "hero", label: t("widget_art_hero") },
            ]}
          />
        </SettingField>
      )}

      <div className="setting-row">
        <span className="setting-field__label">
          {t("widget_setting_stats")}
        </span>
        <Toggle
          checked={config.stats}
          label={t("widget_setting_stats")}
          onChange={(value) => onChange({ stats: value })}
        />
      </div>
    </>
  );
}
