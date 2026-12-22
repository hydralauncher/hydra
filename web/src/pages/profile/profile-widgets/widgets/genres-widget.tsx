import { useState } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import { formatNumber } from "@renderer/helpers";
import { GenresRing } from "./genres-ring";
import { useTip } from "../tooltip/use-tip";
import { useElementSize } from "./use-element-size";
import {
  fitGenreRows,
  genreTone,
  readGenresLook,
  readGenresShow,
} from "./genres-settings-model";
import { useTopGenres, type TopGenre } from "./use-top-genres";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";
import "./widget-text.scss";
import "./genres-widget.scss";

export function GenresWidget({
  widgetId,
  settings,
  size,
}: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const show = readGenresShow(settings);
  const genres = useTopGenres(show, widgetId, settings);
  const [hovered, setHovered] = useState(-1);
  const tip = useTip();
  const [ref, box] = useElementSize<HTMLDivElement>();
  const look = readGenresLook(settings);
  const label = t("widget_genres_name");

  if (genres === null) return null;
  if (genres.items.length === 0) {
    return <WidgetEmpty label={label} text={t("widget_genres_empty")} />;
  }

  const { items } = genres;
  const name = (genre: TopGenre) =>
    genre.isOther ? t("widget_genres_other") : genre.genre;
  const amount = (genre: TopGenre) =>
    show === "games" ? genre.gamesCount : genre.playTimeInSeconds;
  const total = items.reduce((sum, genre) => sum + amount(genre), 0) || 1;
  const shares = items.map((genre) => (amount(genre) / total) * 100);
  const maxShare = Math.max(...shares) || 1;
  const value = (genre: TopGenre, index: number) =>
    show === "games"
      ? t("widget_genres_games", { count: genre.gamesCount })
      : `${Math.round(shares[index])}%`;
  const describe = (genre: TopGenre, index: number) =>
    `${name(genre)}, ${value(genre, index)}`;
  const headTotal =
    show === "games"
      ? genres.totalGames
      : Math.round(genres.totalPlayTimeInSeconds / 3600);
  const headUnit =
    show === "games"
      ? t("widget_genres_games_unit", { count: genres.totalGames })
      : t("widget_hours_suffix");
  const isHalf = look === "radial" && size.w === 1 && size.h === 1;
  const rowCount = fitGenreRows(look, size, box.height, items.length);
  const rows = items.slice(0, rowCount);
  const more = look === "radial" ? 0 : items.length - rowCount;
  const focus = items[hovered > -1 ? hovered : 0];
  const pieceProps = (index: number) => {
    const genre = items[index];
    const props = tip(
      index >= rowCount
        ? { kind: "text", text: `${name(genre)} · ${value(genre, index)}` }
        : null
    );
    return {
      ...props,
      onPointerEnter: (event: React.PointerEvent<Element>) => {
        setHovered(index);
        props.onPointerEnter(event);
      },
      onPointerLeave: () => {
        setHovered(-1);
        props.onPointerLeave();
      },
    };
  };
  const state = (index: number) => ({
    "genres__item--on": hovered === index,
    "genres__item--dim": hovered > -1 && hovered !== index,
  });

  const legend = rows.length > 0 && (
    <div className="genres__rows">
      {rows.map((genre, index) => (
        <div
          key={genre.genre}
          className={cn("genres__row genres__item", state(index))}
          onPointerEnter={() => setHovered(index)}
          onPointerLeave={() => setHovered(-1)}
        >
          <i style={{ background: genreTone(index) }} />
          <span>{name(genre)}</span>
          <b>{value(genre, index)}</b>
        </div>
      ))}
    </div>
  );

  return (
    <div
      ref={ref}
      className={cn(
        "genres",
        `genres--${look}`,
        `genres--${size.w}x${size.h}`,
        {
          "genres--half": isHalf,
        }
      )}
    >
      <span className="widget-text__label">{label}</span>

      {look === "strip" && (
        <>
          <div className="genres__head">
            <span className="genres__big">
              {formatNumber(headTotal)}
              <i> {headUnit}</i>
            </span>
            <span className="genres__side">
              {t("widget_genres_count", { count: items.length })}
            </span>
          </div>
          <div className="genres__strip">
            {items.map((genre, index) => (
              <i
                key={genre.genre}
                className={cn("genres__piece genres__item", state(index))}
                style={{
                  flexGrow: shares[index],
                  background: genreTone(index),
                }}
                aria-label={describe(genre, index)}
                {...pieceProps(index)}
              />
            ))}
          </div>
          {legend}
        </>
      )}

      {look === "bars" && (
        <div className="genres__bars">
          {rows.map((genre, index) => (
            <div
              key={genre.genre}
              className={cn("genres__bar genres__item", state(index))}
              onPointerEnter={() => setHovered(index)}
              onPointerLeave={() => setHovered(-1)}
            >
              <div className="genres__bar-text">
                <span>{name(genre)}</span>
                <b>{value(genre, index)}</b>
              </div>
              <div className="genres__bar-track">
                <i
                  style={{
                    width: `${((shares[index] / maxShare) * 100).toFixed(1)}%`,
                    background: genreTone(index),
                  }}
                />
              </div>
            </div>
          ))}
        </div>
      )}

      {look === "radial" && (
        <div className="genres__radial">
          <div className="genres__ring">
            <GenresRing
              genres={items}
              shares={shares}
              isHalf={isHalf}
              hovered={hovered}
              pieceProps={pieceProps}
            />
            <div className="genres__center">
              <b>
                {show === "games"
                  ? formatNumber(focus.gamesCount)
                  : value(focus, hovered > -1 ? hovered : 0)}
              </b>
              <span>{name(focus)}</span>
            </div>
          </div>
          {legend}
        </div>
      )}

      {more > 0 && (
        <span className="genres__more">
          {t("widget_genres_more", { count: more })}
        </span>
      )}
    </div>
  );
}
