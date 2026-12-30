import type { ComponentType } from "react";
import { createEngineWidget } from "../game-engine/engine-widget";
import type { EngineGame } from "../game-engine/engine-widget";
import { createLanguagePicker } from "../game-engine/game-language";
import type { WidgetProps } from "../widget-props";
import { readP3R } from "./p3r-data";
import { p3rFiles } from "./p3r-files";
import type { P3RData, P3RWidgetType } from "./p3r-types";
import { readP3RStory } from "./use-p3r";

const game: EngineGame<P3RData> = {
  prefix: "widget_p3r",
  load: async () => {
    const [{ createP3REngine }, { p3rLook }] = await Promise.all([
      import("./engine/p3r-engine.js"),
      import("./engine/p3r-look"),
    ]);
    return { createEngine: createP3REngine, look: p3rLook };
  },
  files: p3rFiles,
  read: readP3R,
  readSlot: readP3RStory,
  ...createLanguagePicker([
    { id: "en", locale: "en" },
    { id: "de", locale: "de" },
    { id: "es", locale: "es" },
    { id: "fr", locale: "fr" },
    { id: "it", locale: "it" },
    { id: "ja", locale: "ja" },
    { id: "ko", locale: "ko" },
    { id: "pl", locale: "pl" },
    { id: "pt-BR", locale: "pt-BR" },
    { id: "ru", locale: "ru" },
    { id: "tr", locale: "tr" },
    { id: "zh", locale: "zh-Hans" },
  ]),
};

const widget = (type: P3RWidgetType, tile: string, ...sizes: string[]) =>
  createEngineWidget(game, { type, tile, sizes });

export const p3rWidgets: Record<P3RWidgetType, ComponentType<WidgetProps>> = {
  g_p3r_hero: widget("g_p3r_hero", "hero", "2x1", "3x1"),
  g_p3r_today: widget("g_p3r_today", "today", "1x1", "2x1"),
  g_p3r_moon: widget("g_p3r_moon", "full-moon", "1x1", "2x1"),
  g_p3r_links: widget("g_p3r_links", "social-links", "2x2", "3x2"),
  g_p3r_social: widget("g_p3r_social", "social-stats", "2x2", "2x1"),
  g_p3r_party: widget("g_p3r_party", "party", "2x2", "3x2"),
  g_p3r_persona: widget("g_p3r_persona", "persona", "2x3", "3x2"),
  g_p3r_compendium: widget("g_p3r_compendium", "compendium", "1x1", "2x1"),
  g_p3r_items: widget("g_p3r_items", "items", "1x1", "2x1"),
  g_p3r_calendar: widget("g_p3r_calendar", "calendar", "2x2", "1x2"),
  g_p3r_saves: widget("g_p3r_saves", "saves", "3x2", "2x2"),
  g_p3r_requests: widget("g_p3r_requests", "requests", "3x2", "2x2"),
  g_p3r_tartarus: widget("g_p3r_tartarus", "tartarus", "3x2", "2x2"),
};
