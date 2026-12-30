import {
  createContext,
  useContext,
  useMemo,
  useRef,
  type ReactNode,
} from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import type { GameArt } from "../slot-game/game-art";
import { useGameTip } from "../slot-game/game-tip-layer";
import type { StatsBox, StatsView } from "../slot-game/stats-widget";
import { hoursAndMinutes, yearOf, type GameDate } from "./persona-5-royal-data";
import type {
  GameTable,
  Palace,
  Persona5RoyalNames,
  SpriteRect,
} from "./persona-5-royal-names";

const KEY = "widget_persona_5_royal_";
const TABLE_LANGUAGE = "pt-BR";
const TIP_CLASSES = {
  host: "p5r-tip-host",
  tip: "p5r-tip",
  layer: "p5r-tip-layer",
};

export interface Game {
  box: StatsBox;
  scale: number;
  art: GameArt;
  names: Persona5RoyalNames;
  table: GameTable;
  language: string;
  isTranslated: boolean;
  say: (key: string, values?: Record<string, unknown>) => string;
  number: (value: number) => string;
  name: (id: string) => string;
  sprite: (id: string) => SpriteRect | undefined;
}

const GameContext = createContext<Game | null>(null);

export function useGame(): Game {
  const game = useContext(GameContext);
  if (!game) throw new Error("A Persona 5 Royal part needs its card");
  return game;
}

export function GameCard({
  view: { box, scale, art, names, text },
  className,
  children,
}: Readonly<{
  view: StatsView<Persona5RoyalNames>;
  className: string;
  children: ReactNode;
}>) {
  const { i18n } = useTranslation("user_profile");
  const rootRef = useRef<HTMLDivElement>(null);
  const { handlers, layer } = useGameTip(rootRef, false, TIP_CLASSES);
  const { language } = i18n;
  const { t, number } = text;
  const { w, h } = box;
  const game = useMemo<Game>(() => {
    const isTranslated = language === TABLE_LANGUAGE;
    const table = isTranslated ? names.pt : names.en;
    return {
      box: { w, h },
      scale,
      art,
      names,
      table,
      language,
      isTranslated,
      say: (key, values) => t(`${KEY}${key}`, { ...values }),
      number,
      name: (id) => {
        const known = names.locations[id] ?? id;
        return table.names[known] ?? known;
      },
      sprite: (id) => table.sprites[id] ?? names.sprites[id],
    };
  }, [w, h, scale, art, names, language, t, number]);

  return (
    <GameContext.Provider value={game}>
      <div ref={rootRef} className={cn("p5r", className)} {...handlers}>
        {children}
      </div>
      {layer}
    </GameContext.Provider>
  );
}

export const timeKey = (time: string) =>
  `time_${time.toLowerCase().replaceAll(" ", "_")}`;

export const timeName = ({ say }: Game, time: string) => say(timeKey(time));

export const monthDay = ({ month, day }: Pick<GameDate, "month" | "day">) =>
  `${month}/${day}`;

export const palaceStart = (palace: Palace) =>
  monthDay({ month: palace[4], day: palace[5] });

export const palaceEnd = (palace: Palace) =>
  monthDay({ month: palace[6], day: palace[7] });

export const monthName = ({ language }: Game, month: number) =>
  new Date(Date.UTC(yearOf(month), month - 1, 1)).toLocaleDateString(language, {
    month: "long",
    timeZone: "UTC",
  });

export const playtimeText = ({ say }: Game, seconds: number) =>
  say("playtime_value", hoursAndMinutes(seconds));
