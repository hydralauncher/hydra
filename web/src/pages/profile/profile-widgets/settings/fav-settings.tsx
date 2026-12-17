import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { CheckIcon, SearchIcon } from "@primer/octicons-react";
import cn from "classnames";
import { useFormat } from "@renderer/hooks";
import { gameCover, gameHero, gameKey } from "../widgets/game-art";
import { readFavSettings } from "../widgets/fav-settings-model";
import { useProfileGames } from "../widgets/use-profile-games";
import { CheckRow, Segmented, SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";

const PICKER_LIMIT = 30;

const lastPlayed = (value: Date | string | null) =>
  value ? new Date(value).getTime() : 0;

export function FavSettings({
  settings,
  size,
  onChange,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const config = readFavSettings(settings);
  const games = useProfileGames();
  const [query, setQuery] = useState("");

  const current = useMemo(() => {
    if (config.game) {
      const key = gameKey(config.game);
      return games.find((game) => gameKey(game) === key) ?? null;
    }
    return games.find((game) => game.isFavorite) ?? null;
  }, [config.game, games]);
  const currentKey = current ? gameKey(current) : null;

  const visible = useMemo(() => {
    const needle = query.trim().toLowerCase();
    return games
      .filter((game) => !needle || game.title.toLowerCase().includes(needle))
      .sort(
        (a, b) => lastPlayed(b.lastTimePlayed) - lastPlayed(a.lastTimePlayed)
      )
      .slice(0, PICKER_LIMIT);
  }, [games, query]);

  const tall = size.w < size.h;
  const arts = current
    ? [
        { value: "default" as const, img: gameCover(current) },
        { value: "hero" as const, img: gameHero(current) },
      ]
    : [];

  return (
    <>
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
        <CheckRow
          checked={config.stats}
          label={t("widget_setting_stats")}
          onChange={(value) => onChange({ stats: value })}
        />
      </SettingField>

      {tall && arts.length > 0 && (
        <SettingField
          label={t("widget_setting_cover")}
          hint={t("widget_setting_cover_hint")}
        >
          <div className="optg optg--cov" role="radiogroup">
            {arts.map(({ value, img }) => {
              const on = config.art === value;
              return (
                <button
                  key={value}
                  type="button"
                  role="radio"
                  aria-checked={on}
                  className={cn("opt", { "opt-on": on })}
                  onClick={() => onChange({ art: value })}
                >
                  <span className="opt__img">
                    {img && <img src={img} alt="" />}
                  </span>
                  <span className="opt__t">{t(`widget_art_${value}`)}</span>
                  <span className="opt__ck">
                    <CheckIcon size={12} className="ic" />
                  </span>
                </button>
              );
            })}
          </div>
        </SettingField>
      )}

      <SettingField
        label={t("widget_setting_game")}
        hint={t("widget_setting_game_hint")}
      >
        <div className="pkh">
          <span className="edc">{t("widget_pick_one")}</span>
          <label className="pick__s">
            <SearchIcon size={16} className="ic" />
            <input
              type="text"
              value={query}
              placeholder={t("widget_search_games")}
              aria-label={t("widget_search_games")}
              onChange={(event) => setQuery(event.target.value)}
            />
          </label>
        </div>
        {visible.length === 0 && (
          <p className="phint">{t("widget_no_games")}</p>
        )}
        <div className="optg optg--list">
          {visible.map((game) => {
            const key = gameKey(game);
            const on = key === currentKey;
            const art = gameCover(game);
            return (
              <button
                key={key}
                type="button"
                role="checkbox"
                aria-checked={on}
                className={cn("opt", { "opt-on": on })}
                title={game.title}
                onClick={() =>
                  onChange({ shop: game.shop, objectId: game.objectId })
                }
              >
                <span className="opt__img">
                  {art && <img src={art} alt="" loading="lazy" />}
                </span>
                <span className="opt__tx">
                  <span className="opt__t">{game.title}</span>
                  <span className="opt__s">
                    {t("widget_hours_short", {
                      hours: formatNumber(
                        Math.round(game.playTimeInSeconds / 3600)
                      ),
                    })}
                  </span>
                </span>
                <span className="opt__ck">
                  <CheckIcon size={12} className="ic" />
                </span>
              </button>
            );
          })}
        </div>
      </SettingField>
    </>
  );
}
