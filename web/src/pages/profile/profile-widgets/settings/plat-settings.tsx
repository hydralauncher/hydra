import { useTranslation } from "react-i18next";
import { EyeClosedIcon, EyeIcon, TrophyIcon } from "@primer/octicons-react";
import { useFormat } from "@renderer/hooks";
import type { UserGame } from "@types";
import { gameCover, gameKey } from "../widgets/game-art";
import { platShownMax } from "../widgets/plat-settings-model";
import { useCompletedGames } from "../widgets/use-completed-games";
import { ListEmpty, SearchEmpty } from "./list-empty";
import { ListSearch } from "./list-search";
import { SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";
import { SortableList } from "./sortable-list";
import { useListSearch } from "./use-list-search";
import "./plat-settings.scss";

const toRef = ({ shop, objectId }: UserGame) => ({ shop, objectId });

export function PlatSettings({
  settings,
  onChange,
  say,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const { shown, hidden } = useCompletedGames(settings);
  const search = useListSearch();
  const isFull = shown.length >= platShownMax();

  const save = (next: UserGame[]) => {
    const visible = new Set(next);
    onChange({
      order: next.map(toRef),
      hidden: [...shown, ...hidden]
        .filter((game) => !visible.has(game))
        .map(toRef),
    });
  };

  const toggle = (game: UserGame) => {
    if (shown.includes(game)) {
      if (shown.length === 1) return say(t("widget_plat_keep_one"));
      return save(shown.filter((item) => item !== game));
    }
    if (isFull) return say(t("widget_plat_full", { max: platShownMax() }));
    save([...shown, game]);
  };

  const rows = [...shown, ...hidden].filter((game) =>
    search.matches(game.title)
  );

  if (shown.length + hidden.length === 0) {
    return (
      <ListEmpty
        icon={TrophyIcon}
        title={t("widget_plat_empty_title")}
        text={t("widget_plat_empty_text")}
      />
    );
  }

  return (
    <SettingField
      label={t("widget_plat_games")}
      count={t("widget_plat_count", {
        count: shown.length,
        max: platShownMax(),
      })}
      hint={t("widget_plat_hint")}
    >
      <ListSearch search={search} label={t("widget_plat_search")} />
      {rows.length === 0 ? (
        <SearchEmpty query={search.query} onClear={search.clear} />
      ) : (
        <SortableList
          items={rows}
          getKey={gameKey}
          onReorder={save}
          isHidden={(game) => !shown.includes(game)}
          isLocked={search.isSearching}
          numberOf={(game) => shown.indexOf(game) + 1}
          rowClassName={(game) =>
            isFull && !shown.includes(game)
              ? "sortable-list__row--full"
              : undefined
          }
        >
          {(game) => {
            const isShown = shown.includes(game);
            const label = t(isShown ? "widget_plat_hide" : "widget_plat_show", {
              name: game.title,
            });
            const cover = gameCover(game);
            return (
              <>
                {cover ? (
                  <img className="plat-order__cover" src={cover} alt="" />
                ) : (
                  <span className="plat-order__cover" />
                )}
                <span className="plat-order__text">
                  <b>{game.title}</b>
                  <span>
                    {t("widget_hours_short", {
                      hours: formatNumber(
                        Math.round(game.playTimeInSeconds / 3600)
                      ),
                    })}
                  </span>
                </span>
                <button
                  type="button"
                  className="sortable-list__eye"
                  aria-pressed={isShown}
                  aria-label={label}
                  title={label}
                  onClick={() => toggle(game)}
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
