import { useTranslation } from "react-i18next";
import { TrophyIcon } from "@primer/octicons-react";
import type { UserGame } from "@types";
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

function PlatCard({ game }: Readonly<{ game: UserGame }>) {
  const art = gameHero(game) ?? gameCover(game);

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
      event.currentTarget.style.removeProperty(name),
    );
  };

  return (
    <div className="plat-one" onPointerMove={tilt} onPointerLeave={rest}>
      <span className="plat-one__rays" aria-hidden />
      <div className="plat-one__card" title={game.title}>
        {art && <img className="plat-one__img" src={art} alt="" />}
        <span className="plat-one__shine" aria-hidden />
        <CompleteMark className="plat-one__mark" />
      </div>
    </div>
  );
}

export function PlatWidget({ size }: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const games = useCompletedGames();
  const color = useHighlight();
  const [ref, box] = useElementSize<HTMLDivElement>();
  const label = t("widget_plat_name");
  const ink = needsInk(color) ? "#141414" : "#fff";

  if (games.length === 0) {
    return <WidgetEmpty label={label} text={t("widget_plat_empty")} />;
  }

  if (size.w === 1 && size.h === 1) {
    return (
      <div
        className="plat"
        style={{ "--plat-ink": ink } as React.CSSProperties}
      >
        <PlatCard game={games[0]} />
      </div>
    );
  }

  const layout = fitShelves(box.width, box.height, size.h);
  const capacity = layout.perRow * size.h;
  const overflow = games.length > capacity;
  const shown = overflow ? games.slice(0, capacity - 1) : games;
  const restCount = games.length - shown.length;
  const cells: (UserGame | "more")[] = overflow ? [...shown, "more"] : shown;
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
              {cells
                .slice(row * layout.perRow, (row + 1) * layout.perRow)
                .map((cell) =>
                  cell === "more" ? (
                    <div key="more" className="plat__slot" style={cover}>
                      <div className="plat__item plat__item--more">
                        <span>+{restCount}</span>
                      </div>
                    </div>
                  ) : (
                    <div
                      key={gameKey(cell)}
                      className="plat__slot"
                      style={cover}
                      title={cell.title}
                    >
                      <div className="plat__item">
                        {gameCover(cell) && (
                          <img src={gameCover(cell) ?? ""} alt={cell.title} />
                        )}
                        <CompleteMark />
                      </div>
                    </div>
                  ),
                )}
            </div>
          ))}
      </div>
    </div>
  );
}
