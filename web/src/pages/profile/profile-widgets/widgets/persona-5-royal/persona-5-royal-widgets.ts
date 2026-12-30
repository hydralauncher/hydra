import type { ComponentType } from "react";
import { createEngineWidget } from "../game-engine/engine-widget";
import type { EngineGame } from "../game-engine/engine-widget";
import { createLanguagePicker } from "../game-engine/game-language";
import type { WidgetProps } from "../widget-props";
import { readPersona5Royal } from "./persona-5-royal-data";
import { persona5RoyalFiles } from "./persona-5-royal-files";
import type {
  Persona5RoyalData,
  Persona5RoyalWidgetType,
} from "./persona-5-royal-types";

const game: EngineGame<Persona5RoyalData> = {
  prefix: "widget_persona_5_royal",
  load: async () => {
    const [{ createPersona5RoyalEngine }, { persona5RoyalLook }] =
      await Promise.all([
        import("./engine/persona-5-royal-engine.js"),
        import("./engine/persona-5-royal-look"),
      ]);
    return { createEngine: createPersona5RoyalEngine, look: persona5RoyalLook };
  },
  files: persona5RoyalFiles,
  read: readPersona5Royal,
  ...createLanguagePicker([
    { id: "en", locale: "en" },
    { id: "de", locale: "de" },
    { id: "es", locale: "es" },
    { id: "fr", locale: "fr" },
    { id: "it", locale: "it" },
    { id: "ja", locale: "ja" },
    { id: "ko", locale: "ko" },
    { id: "pt", locale: "pt-BR" },
    { id: "zhs", locale: "zh-Hans" },
    { id: "zht", locale: "zh-Hant" },
  ]),
};

const widget = (
  type: Persona5RoyalWidgetType,
  tile: string,
  ...sizes: string[]
) => createEngineWidget(game, { type, tile, sizes });

export const persona5RoyalWidgets: Record<
  Persona5RoyalWidgetType,
  ComponentType<WidgetProps>
> = {
  g_persona_5_royal_card: widget(
    "g_persona_5_royal_card",
    "phantom-card",
    "3x1",
    "2x1",
    "4x1"
  ),
  g_persona_5_royal_date: widget(
    "g_persona_5_royal_date",
    "date",
    "1x1",
    "2x1"
  ),
  g_persona_5_royal_playtime: widget(
    "g_persona_5_royal_playtime",
    "play-time",
    "1x1"
  ),
  g_persona_5_royal_social: widget(
    "g_persona_5_royal_social",
    "social-stats",
    "3x1",
    "2x2"
  ),
  g_persona_5_royal_confidants: widget(
    "g_persona_5_royal_confidants",
    "confidants",
    "3x2",
    "2x2",
    "4x2"
  ),
  g_persona_5_royal_thieves: widget(
    "g_persona_5_royal_thieves",
    "phantom-thieves",
    "1x2",
    "2x2"
  ),
  g_persona_5_royal_persona: widget(
    "g_persona_5_royal_persona",
    "persona",
    "3x1",
    "2x2",
    "4x1"
  ),
  g_persona_5_royal_velvet: widget(
    "g_persona_5_royal_velvet",
    "velvet-room",
    "1x1",
    "2x1"
  ),
  g_persona_5_royal_calendar: widget(
    "g_persona_5_royal_calendar",
    "calendar",
    "2x2"
  ),
  g_persona_5_royal_calling: widget(
    "g_persona_5_royal_calling",
    "calling-card",
    "2x1"
  ),
  g_persona_5_royal_run: widget("g_persona_5_royal_run", "playthrough", "1x1"),
  g_persona_5_royal_items: widget(
    "g_persona_5_royal_items",
    "items",
    "1x1",
    "2x1"
  ),
  g_persona_5_royal_journey: widget(
    "g_persona_5_royal_journey",
    "journey",
    "3x1",
    "4x1"
  ),
  g_persona_5_royal_saves: widget("g_persona_5_royal_saves", "saves", "4x2"),
  g_persona_5_royal_awards: widget("g_persona_5_royal_awards", "awards", "4x2"),
};
