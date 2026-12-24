import { useContext, useEffect, useId, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { AppsIcon, ChevronDownIcon } from "@primer/octicons-react";
import cn from "classnames";
import { userProfileContext } from "@renderer/context";
import type { WidgetType } from "../layout/layout-document";
import { widgetDefaults, widgetSizes } from "../layout/layout-rules";
import {
  WIDGET_REGISTRY,
  type StatsGame,
  type WidgetSpec,
} from "../registry/widget-registry";
import { PreviewImage } from "../registry/preview-image";
import { useGameIconUrl } from "../registry/widget-previews";
import { preloadPreviews } from "../widgets/use-previewed-widget";
import { Collapse } from "./collapse";

const NAME_SEPARATOR = " · ";

interface GameGroupsProps {
  items: readonly WidgetSpec[];
  placedTypes: ReadonlySet<WidgetType>;
  searching: boolean;
  openGames: ReadonlySet<StatsGame>;
  onToggle: (game: StatsGame) => void;
  renderTile: (spec: WidgetSpec, name?: string) => ReactNode;
}

interface GameGroupProps extends Omit<
  GameGroupsProps,
  "openGames" | "onToggle"
> {
  game: StatsGame;
  open: boolean;
  onToggle: () => void;
}

function GameIcon({ game }: Readonly<{ game: StatsGame }>) {
  const src = useGameIconUrl(game);
  const glyph = (
    <span className="widget-game__icon widget-game__icon--none">
      <AppsIcon size={16} />
    </span>
  );
  if (!src) return glyph;
  return (
    <PreviewImage src={src} className="widget-game__icon" fallback={glyph} />
  );
}

function GameGroup({
  game,
  items,
  placedTypes,
  searching,
  open,
  onToggle,
  renderTile,
}: Readonly<GameGroupProps>) {
  const { t } = useTranslation("user_profile");
  const tilesId = useId();
  const nameOf = (spec: WidgetSpec) => t(`widget_${spec.id}_name`);
  const label = nameOf(items[0]).split(NAME_SEPARATOR)[0];
  const added = WIDGET_REGISTRY.filter(
    (spec) => spec.statsGame === game && placedTypes.has(spec.id)
  ).length;
  const shown = searching || open;
  const [animated, setAnimated] = useState(false);
  if (searching && animated) setAnimated(false);
  const ownerId = useContext(userProfileContext).userProfile?.id;

  useEffect(() => {
    if (!open || !ownerId) return;
    preloadPreviews(
      ownerId,
      WIDGET_REGISTRY.filter((spec) => spec.statsGame === game).flatMap(
        (spec) =>
          widgetSizes(spec.id)
            .slice(0, 1)
            .map(([w, h]) => ({
              type: spec.id,
              size: { w, h },
              settings: widgetDefaults(spec.id),
            }))
      )
    );
  }, [open, ownerId, game]);

  return (
    <>
      <button
        type="button"
        className={cn("widget-game", { "widget-game--open": shown })}
        aria-expanded={shown}
        aria-controls={shown ? tilesId : undefined}
        onClick={() => {
          if (searching) return;
          setAnimated(true);
          onToggle();
        }}
      >
        <GameIcon game={game} />
        <span className="widget-game__text">
          <b>{label}</b>
          {added > 0 && (
            <span>{t("widgets_game_on_profile", { count: added })}</span>
          )}
        </span>
        <span className="widget-game__line" aria-hidden="true" />
        <span className="widget-game__count">{items.length}</span>
        <ChevronDownIcon size={16} className="widget-game__chevron" />
      </button>
      <Collapse id={tilesId} open={shown} animated={animated}>
        <div className="widgets-panel__tiles">
          {items.map((spec) => {
            const name = nameOf(spec);
            const prefix = `${label}${NAME_SEPARATOR}`;
            return renderTile(
              spec,
              name.startsWith(prefix) ? name.slice(prefix.length) : name
            );
          })}
        </div>
      </Collapse>
    </>
  );
}

export function GameGroups({
  openGames,
  onToggle,
  ...props
}: Readonly<GameGroupsProps>) {
  const games = new Map<StatsGame, WidgetSpec[]>();
  for (const spec of props.items) {
    if (!spec.statsGame) continue;
    const list = games.get(spec.statsGame);
    if (list) list.push(spec);
    else games.set(spec.statsGame, [spec]);
  }

  const loose = props.items.filter((spec) => !spec.statsGame);

  return (
    <>
      {[...games].map(([game, items]) => (
        <GameGroup
          key={game}
          {...props}
          game={game}
          items={items}
          open={openGames.has(game)}
          onToggle={() => onToggle(game)}
        />
      ))}
      {loose.length > 0 && (
        <div className="widgets-panel__tiles">
          {loose.map((spec) => props.renderTile(spec))}
        </div>
      )}
    </>
  );
}
