import { useContext } from "react";
import { useTranslation } from "react-i18next";
import { TrophyIcon } from "@primer/octicons-react";
import type { UserGame } from "@types";
import { userProfileContext } from "@renderer/context";
import { useTip } from "../tooltip/use-tip";
import { gameCover, gameHero, gameKey } from "./game-art";
import { useHighlight } from "./highlight-context";
import { needsInk } from "./level-gradient";
import { fitShelves } from "./shelf-layout";
import { useCompletedGames } from "./use-completed-games";
import { useElementSize } from "./use-element-size";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";
import "./widget-text.scss";
import "./plat-widget.scss";

function CompleteMark({ className }: Readonly<{ className?: string }>) {
  return (
    <span className={`plat-mark ${className ?? ""}`}>
      <TrophyIcon size={11} />
      <span>100%</span>
    </span>
  );
}

function PlatCard({
  game,
  userId,
}: Readonly<{ game: UserGame; userId: string }>) {
  const art = gameHero(game) ?? gameCover(game);
  const tip = useTip();

  const tilt = (event: React.PointerEvent<HTMLDivElement>) => {
    const box = event.currentTarget.getBoundingClientRect();
    const x = (event.clientX - box.left) / box.width - 0.5;
    const y = (event.clientY - box.top) / box.height - 0.5;
    const { style } = event.currentTarget;
    style.setProperty("--rx", `${(-y * 14).toFixed(2)}deg`);
    style.setProperty("--ry", `${(x * 18).toFixed(2)}deg`);
    style.setProperty("--mx", `${((x + 0.5) * 100).toFixed(1)}%`);
    style.setProperty("--my", `${((y + 0.5) * 100).toFixed(1)}%`);
  };

  const rest = (event: React.PointerEvent<HTMLDivElement>) => {
    ["--rx", "--ry", "--mx", "--my"].forEach((name) =>
      event.currentTarget.style.removeProperty(name)
    );
  };

  return (
    <div className="plat-one" onPointerMove={tilt} onPointerLeave={rest}>
      <span className="plat-one__rays" aria-hidden />
      <div className="plat-one__card" {...tip({ kind: "plat", userId, game })}>
        {art && <img className="plat-one__img" src={art} alt="" />}
        <span className="plat-one__shine" aria-hidden />
        <CompleteMark className="plat-one__mark" />
      </div>
    </div>
  );
}

export function PlatWidget({
  widgetId,
  settings,
  size,
}: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const { shown: games } = useCompletedGames(settings, widgetId);
  const color = useHighlight();
  const [ref, box] = useElementSize<HTMLDivElement>();
  const label = t("widget_plat_name");
  const ink = needsInk(color) ? "#141414" : "#fff";
  const tip = useTip();
  const userId = useContext(userProfileContext).userProfile?.id ?? "";

  if (games.length === 0) {
    return <WidgetEmpty label={label} text={t("widget_plat_empty")} />;
  }

  if (size.w === 1 && size.h === 1) {
    return (
      <div
        className="plat"
        style={{ "--plat-ink": ink } as React.CSSProperties}
      >
        <PlatCard game={games[0]} userId={userId} />
      </div>
    );
  }

  const layout = fitShelves(box.width, box.height, size.h);
  const capacity = layout.perRow * size.h;
  const shown = games.slice(0, capacity);
  const rest = games.slice(capacity);
  const cover = { width: layout.coverWidth, height: layout.coverHeight };

  return (
    <div
      ref={ref}
      className="plat plat--shelves"
      style={
        {
          "--plat-ink": ink,
          "--row": `${layout.rowHeight}px`,
        } as React.CSSProperties
      }
    >
      <span className="widget-text__label">{label}</span>
      <div className="plat__shelves">
        {box.width > 0 &&
          Array.from({ length: size.h }, (_, row) => (
            <div key={row} className="plat__shelf" style={{ gap: layout.gap }}>
              {shown
                .slice(row * layout.perRow, (row + 1) * layout.perRow)
                .map((game) => (
                  <div key={gameKey(game)} className="plat__slot" style={cover}>
                    <div className="plat__box">
                      <div
                        className="plat__item"
                        {...tip({ kind: "plat", userId, game })}
                      >
                        {gameCover(game) && (
                          <img src={gameCover(game) ?? ""} alt={game.title} />
                        )}
                        <CompleteMark />
                      </div>
                      {rest.length > 0 && game === shown.at(-1) && (
                        <span
                          className="plat__more"
                          {...tip({ kind: "shelf", userId, games: rest })}
                        >
                          +{rest.length}
                        </span>
                      )}
                    </div>
                  </div>
                ))}
            </div>
          ))}
      </div>
    </div>
  );
}
