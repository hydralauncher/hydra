import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  AlertIcon,
  ArrowLeftIcon,
  ImageIcon,
  SearchIcon,
} from "@primer/octicons-react";
import cn from "classnames";
import { Button } from "@renderer/components";
import type { CaseSearchEdge } from "../widgets/case/case-api";
import { CASE_PLATFORMS, consoleLabel } from "../widgets/case/case-text";
import { ListEmpty } from "./list-empty";
import { useCaseSearch } from "./use-case-search";
import "./game-picker.scss";
import "./case-settings.scss";

const SKELETON_TILES = [0, 1, 2, 3, 4, 5, 6, 7, 8];

interface CaseGamePickerProps {
  selectedId: string | null;
  onPick: (game: CaseSearchEdge) => void;
  onBack: (() => void) | null;
}

export function CaseGamePicker({
  selectedId,
  onPick,
  onBack,
}: Readonly<CaseGamePickerProps>) {
  const { t } = useTranslation("user_profile");
  const [query, setQuery] = useState("");
  const [platform, setPlatform] = useState("");
  const search = useCaseSearch(query, platform);

  return (
    <div className="case-picker">
      <div className="case-picker__head">
        {onBack && (
          <button
            type="button"
            className="case-picker__back"
            aria-label={t("widget_case_back")}
            onClick={onBack}
          >
            <ArrowLeftIcon size={16} />
          </button>
        )}
        <span className="widget-settings__label">
          {t("widget_case_choose")}
        </span>
      </div>

      <div className="case-picker__filters">
        <label className="game-picker__search">
          <SearchIcon size={16} />
          <input
            type="search"
            spellCheck={false}
            value={query}
            maxLength={100}
            placeholder={t("widget_case_search_classics")}
            aria-label={t("widget_case_search")}
            onChange={(event) => setQuery(event.target.value)}
          />
        </label>

        <select
          className="case-picker__console"
          aria-label={t("widget_case_console")}
          value={platform}
          onChange={(event) => setPlatform(event.target.value)}
        >
          <option value="">{t("widget_case_all_consoles")}</option>
          {CASE_PLATFORMS.map((item) => (
            <option key={item.key} value={item.key}>
              {item.label}
            </option>
          ))}
        </select>
      </div>

      {search.status === "loading" && (
        <div
          className="case-picker__grid"
          role="status"
          aria-label={t("widget_case_searching")}
        >
          {SKELETON_TILES.map((tile) => (
            <span key={tile} className="case-tile case-tile--skeleton">
              <i />
            </span>
          ))}
        </div>
      )}

      {search.status === "failed" && (
        <ListEmpty
          icon={AlertIcon}
          title={t("widget_case_failed_title")}
          text={t("widget_case_failed_text")}
          action={{ label: t("widget_case_retry"), onClick: search.retry }}
        />
      )}

      {search.status === "ready" &&
        search.edges.length === 0 &&
        !search.hasMore && (
          <ListEmpty
            icon={SearchIcon}
            title={t("widget_case_none_title")}
            text={t("widget_case_none_text")}
          />
        )}

      {search.edges.length > 0 && (
        <div className="case-picker__grid">
          {search.edges.map((game) => {
            const isOn = game.objectId === selectedId;
            return (
              <button
                key={game.objectId}
                type="button"
                aria-pressed={isOn}
                className={cn("case-tile", { "case-tile--on": isOn })}
                onClick={() => onPick(game)}
              >
                <span className="case-tile__cover">
                  {game.coverUrl ? (
                    <img src={game.coverUrl} alt="" loading="lazy" />
                  ) : (
                    <ImageIcon size={16} />
                  )}
                </span>
                <b>{game.title}</b>
                <span className="case-tile__console">
                  {consoleLabel(game.platform)}
                </span>
              </button>
            );
          })}
        </div>
      )}

      {search.hasMore && (
        <Button
          theme="outline"
          size="small"
          disabled={search.isLoadingMore}
          onClick={() => void search.loadMore()}
        >
          {t("widget_case_more")}
        </Button>
      )}
    </div>
  );
}
