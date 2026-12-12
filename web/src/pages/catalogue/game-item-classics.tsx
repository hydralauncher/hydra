import {
  QuestionIcon,
  PlusIcon,
  CheckIcon,
  DeviceDesktopIcon,
} from "@primer/octicons-react";
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";

import { Badge } from "@renderer/components/badge/badge";
import { Link } from "@renderer/components/link/link";
import { buildGameDetailsPath } from "@renderer/helpers";
import { useAppSelector, useLibrary } from "@renderer/hooks";
import { logger } from "@renderer/logger";

import type { CatalogueSearchResult } from "@types";

import { platformLabel } from "./platform-label";
import "./game-item-classics.scss";

import { bridge } from "@renderer/platform";
// The first three sources, then "+N"; the row wraps instead of clipping.
const MAX_SOURCE_BADGES = 3;
// The Recomp line's icon, at its text's size ($small-font-size).
const RECOMPILATION_ICON_SIZE = 12;

function SourceBadges({ sources }: Readonly<{ sources: string[] }>) {
  if (sources.length === 0) return null;

  const visible = sources.slice(0, MAX_SOURCE_BADGES);
  const hidden = sources.length - visible.length;

  return (
    <div className="game-item-classics__repackers">
      {visible.map((sourceName) => (
        <Badge key={sourceName}>{sourceName}</Badge>
      ))}
      {hidden > 0 && <Badge>+{hidden}</Badge>}
    </div>
  );
}

export interface GameItemClassicsProps {
  game: CatalogueSearchResult;
  showRecompilationBadge: boolean;
}

export function GameItemClassics({
  game,
  showRecompilationBadge,
}: GameItemClassicsProps) {
  const { i18n, t } = useTranslation("game_details");
  const language = i18n.language.split("-")[0];

  const { steamGenres } = useAppSelector((state) => state.catalogueSearch);

  const { library, updateLibrary } = useLibrary();
  const [isAddingToLibrary, setIsAddingToLibrary] = useState(false);
  const [added, setAdded] = useState(false);

  useEffect(() => {
    const exists = library.some(
      (libItem) =>
        libItem.shop === game.shop && libItem.objectId === game.objectId
    );
    setAdded(exists);
  }, [library, game.shop, game.objectId]);

  const addGameToLibrary = async () => {
    if (added || isAddingToLibrary) return;

    setIsAddingToLibrary(true);

    try {
      await bridge.addGameToLibrary(
        game.shop,
        game.objectId,
        game.title,
        game.platform ?? null
      );
      updateLibrary();
    } catch (error) {
      logger.error(error);
    } finally {
      setIsAddingToLibrary(false);
    }
  };

  const genres = useMemo(() => {
    return game.genres?.map((genre) => {
      const index = steamGenres["en"]?.findIndex(
        (steamGenre) => steamGenre === genre
      );

      if (
        index !== undefined &&
        steamGenres[language] &&
        steamGenres[language][index]
      ) {
        return steamGenres[language][index];
      }

      return genre;
    });
  }, [game.genres, language, steamGenres]);

  const hasRecompilation =
    showRecompilationBadge && (game.recompilations?.length ?? 0) > 0;

  return (
    <article className="game-item-classics">
      <Link
        data-track="game_card"
        to={buildGameDetailsPath(game)}
        className="game-item-classics__link"
      >
        <div className="game-item-classics__cover">
          {game.libraryImageUrl ? (
            <>
              <img
                className="game-item-classics__cover-backdrop"
                src={game.libraryImageUrl}
                alt=""
                aria-hidden="true"
                loading="lazy"
              />
              <img
                className="game-item-classics__cover-image"
                src={game.libraryImageUrl}
                alt={game.title}
                loading="lazy"
              />
            </>
          ) : (
            <div className="game-item-classics__cover-placeholder">
              <QuestionIcon size={32} />
            </div>
          )}
        </div>

        <div className="game-item-classics__details">
          <span className="game-item-classics__title" title={game.title}>
            {game.title}
          </span>
          <span className="game-item-classics__meta">
            {game.platform && (
              <>
                <span className="game-item-classics__platform">
                  {platformLabel(game.platform)}
                </span>
                {" · "}
              </>
            )}
            {genres && genres.length > 0 ? (
              genres.join(", ")
            ) : (
              <span className="game-item-classics__no-genres">
                {t("no_genres", { ns: "catalogue" })}
              </span>
            )}
          </span>

          {hasRecompilation && (
            <span className="game-item-classics__recompilation">
              <DeviceDesktopIcon
                size={RECOMPILATION_ICON_SIZE}
                aria-hidden="true"
              />
              {t("recompilation_badge", { ns: "catalogue" })}
            </span>
          )}

          <SourceBadges sources={game.downloadSources} />
        </div>
      </Link>

      <button
        data-track="add_to_library"
        type="button"
        className={cn("game-item-classics__plus-wrapper", {
          "game-item-classics__plus-wrapper--added": added,
        })}
        onClick={addGameToLibrary}
        title={added ? t("already_in_library") : t("add_to_library")}
        aria-label={added ? t("already_in_library") : t("add_to_library")}
        disabled={added || isAddingToLibrary}
      >
        {added ? <CheckIcon size={16} /> : <PlusIcon size={16} />}
      </button>
    </article>
  );
}
