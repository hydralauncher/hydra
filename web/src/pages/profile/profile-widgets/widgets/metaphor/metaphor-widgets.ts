import type { ComponentType } from "react";
import { createEngineWidget } from "../game-engine/engine-widget";
import type { EngineGame } from "../game-engine/engine-widget";
import { createLanguagePicker } from "../game-engine/game-language";
import type { WidgetProps } from "../widget-props";
import { readMetaphor } from "./metaphor-data";
import { metaphorFiles } from "./metaphor-files";
import type { MetaphorData, MetaphorWidgetType } from "./metaphor-types";

const game: EngineGame<MetaphorData> = {
  prefix: "widget_metaphor",
  load: async () => {
    const [{ createMetaphorEngine }, { metaphorLook }] = await Promise.all([
      import("./engine/metaphor-engine.js"),
      import("./engine/metaphor-look"),
    ]);
    return { createEngine: createMetaphorEngine, look: metaphorLook };
  },
  files: metaphorFiles,
  read: readMetaphor,
  ...createLanguagePicker([
    { id: "en", locale: "en" },
    { id: "de", locale: "de" },
    { id: "es", locale: "es" },
    { id: "fr", locale: "fr" },
    { id: "it", locale: "it" },
    { id: "ja", locale: "ja" },
    { id: "ko", locale: "ko" },
    { id: "pt-BR", locale: "pt-BR" },
    { id: "ru", locale: "ru" },
    { id: "zh", locale: "zh-CN" },
  ]),
};

const widget = (type: MetaphorWidgetType, tile: string, ...sizes: string[]) =>
  createEngineWidget(game, { type, tile, sizes });

export const metaphorWidgets: Record<
  MetaphorWidgetType,
  ComponentType<WidgetProps>
> = {
  g_metaphor_camp: widget("g_metaphor_camp", "camp", "3x1", "2x1", "4x1"),
  g_metaphor_date: widget("g_metaphor_date", "date", "1x1", "2x1"),
  g_metaphor_virtues: widget("g_metaphor_virtues", "virtues", "3x1", "2x2"),
  g_metaphor_followers: widget(
    "g_metaphor_followers",
    "followers",
    "3x2",
    "2x2",
    "4x2"
  ),
  g_metaphor_items: widget("g_metaphor_items", "items", "1x1", "2x1"),
  g_metaphor_party: widget("g_metaphor_party", "party", "4x2", "3x2"),
  g_metaphor_calendar: widget("g_metaphor_calendar", "calendar", "2x2"),
  g_metaphor_archetypes: widget(
    "g_metaphor_archetypes",
    "archetypes",
    "4x1",
    "2x2"
  ),
  g_metaphor_equipment: widget(
    "g_metaphor_equipment",
    "equipment",
    "1x1",
    "2x1"
  ),
  g_metaphor_parameters: widget("g_metaphor_parameters", "parameters", "1x1"),
  g_metaphor_saves: widget("g_metaphor_saves", "saves", "4x2"),
  g_metaphor_quests: widget("g_metaphor_quests", "quests", "4x2"),
  g_metaphor_ranking: widget("g_metaphor_ranking", "ranking", "2x1", "1x1"),
  g_metaphor_battle: widget("g_metaphor_battle", "battle-stats", "2x1", "2x2"),
};
