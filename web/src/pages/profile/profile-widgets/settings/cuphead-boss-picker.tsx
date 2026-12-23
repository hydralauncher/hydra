import { useState } from "react";
import { useTranslation } from "react-i18next";
import { CheckIcon, SearchIcon, SyncIcon } from "@primer/octicons-react";
import cn from "classnames";
import {
  readBossSetting,
  resultBoss,
  deathBoss,
  shownIsles,
} from "../widgets/cuphead/cuphead-bosses";
import { readResults } from "../widgets/cuphead/cuphead-data";
import {
  CUPHEAD_GRADE_LABEL,
  CUPHEAD_ISLES,
  formatTime,
  levelOf,
} from "../widgets/cuphead/cuphead-tables";
import { useCupheadText } from "../widgets/cuphead/cuphead-text";
import { useCupheadAssetsBase } from "../widgets/cuphead/use-cuphead";
import { useGameArt } from "../widgets/slot-game/game-art";
import type { SlotSection } from "../widgets/slot-game/slot-section";
import { matchesSearch, toSearchText } from "../search-text";
import { SearchEmpty } from "./list-empty";
import { SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";
import "./game-picker.scss";
import "./cuphead-boss-picker.scss";

interface CupheadBossPickerProps extends Pick<
  WidgetSettingsProps,
  "type" | "settings" | "onChange" | "say"
> {
  section: SlotSection | null;
  bosses: readonly string[];
}

export function CupheadBossPicker({
  type,
  section,
  bosses,
  settings,
  onChange,
  say,
}: Readonly<CupheadBossPickerProps>) {
  const { t } = useTranslation("user_profile");
  const assetsBaseUrl = useCupheadAssetsBase(section?.assetsBaseUrl);
  const text = useCupheadText(assetsBaseUrl);
  const art = useGameArt(assetsBaseUrl);
  const [query, setQuery] = useState("");
  const needle = toSearchText(query);
  const isResults = type === "g_cup_results";
  const levels = section?.data ? readResults(section.data).levels : null;
  const picked = readBossSetting(settings);
  const automatic = levels
    ? (isResults ? resultBoss : deathBoss)(levels, null)
    : null;
  const isles = (levels ? shownIsles(levels) : CUPHEAD_ISLES)
    .map((isle) => ({
      ...isle,
      bosses: isle.bosses.filter(
        (boss) =>
          bosses.includes(boss) && matchesSearch(needle, text.levelNames(boss))
      ),
    }))
    .filter((isle) => isle.bosses.length > 0);

  const statusOf = (boss: string) => {
    if (!levels) return null;
    const level = levelOf(levels, boss);
    if (!level.completed) return t("widget_cup_not_beaten");
    const grade = level.grade ? CUPHEAD_GRADE_LABEL[level.grade] : null;
    const time = level.timeMs === null ? null : formatTime(level.timeMs);
    return [grade, time].filter(Boolean).join(" · ");
  };

  const blockedText = (boss: string) => {
    if (!isResults) return null;
    if (!levels) return t("widget_cup_boss_after_save");
    return levelOf(levels, boss).completed ? null : t("widget_cup_not_beaten");
  };

  return (
    <SettingField
      label={t("widget_cup_boss")}
      hint={t(
        isResults ? "widget_cup_boss_hint_results" : "widget_cup_boss_hint"
      )}
    >
      <div className="game-picker cup-boss-picker">
        <label className="game-picker__search">
          <SearchIcon size={16} />
          <input
            type="search"
            spellCheck={false}
            value={query}
            placeholder={t("widget_cup_boss_search")}
            aria-label={t("widget_cup_boss_search")}
            onChange={(event) => setQuery(event.target.value)}
          />
        </label>

        {isles.length === 0 && (
          <SearchEmpty query={query} onClear={() => setQuery("")} />
        )}

        <div
          className="game-picker__list"
          role="listbox"
          aria-label={t("widget_cup_boss")}
        >
          {!needle && (
            <button
              type="button"
              role="option"
              aria-selected={picked === null}
              className={cn("game-picker__row", {
                "game-picker__row--on": picked === null,
              })}
              onClick={() => onChange({ boss: undefined })}
            >
              <span className="cup-boss-picker__auto">
                <SyncIcon size={16} />
              </span>
              <span className="game-picker__text">
                <b>{t("widget_cup_boss_auto")}</b>
                <span className="game-picker__stats">
                  {automatic
                    ? text.level(automatic)
                    : t(
                        isResults
                          ? "widget_cup_boss_auto_results"
                          : "widget_cup_boss_auto_deaths"
                      )}
                </span>
              </span>
              {picked === null && (
                <CheckIcon size={16} className="game-picker__check" />
              )}
            </button>
          )}
          {isles.map((isle) => (
            <div key={isle.id} role="group" aria-label={text.game(isle.world)}>
              <span className="cup-boss-picker__isle">
                {text.game(isle.world)}
              </span>
              {isle.bosses.map((boss) => {
                const isOn = boss === picked;
                const blocked = blockedText(boss);
                const mug = art?.src(`m/${boss}`);
                const status = statusOf(boss);
                return (
                  <button
                    key={boss}
                    type="button"
                    role="option"
                    aria-selected={isOn}
                    aria-disabled={blocked !== null}
                    className={cn("game-picker__row", {
                      "game-picker__row--on": isOn,
                      "cup-boss-picker__row--blocked": blocked !== null,
                    })}
                    onClick={() =>
                      blocked === null ? onChange({ boss }) : say(blocked)
                    }
                  >
                    {mug ? (
                      <img src={mug} alt="" loading="lazy" />
                    ) : (
                      <span className="cup-boss-picker__mug" />
                    )}
                    <span className="game-picker__text">
                      <b>{text.level(boss)}</b>
                      {status && (
                        <span className="game-picker__stats">{status}</span>
                      )}
                    </span>
                    {isOn && (
                      <CheckIcon size={16} className="game-picker__check" />
                    )}
                  </button>
                );
              })}
            </div>
          ))}
        </div>
      </div>
    </SettingField>
  );
}
