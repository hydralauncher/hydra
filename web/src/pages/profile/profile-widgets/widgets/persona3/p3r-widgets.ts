import { CompendiumCard, ItemsCard, SocialCard } from "./p3r-bag";
import { CalendarCard } from "./p3r-calendar";
import { HeroCard } from "./p3r-hero";
import { LinksCard } from "./p3r-links";
import { PartyCard } from "./p3r-party";
import { PersonaCard } from "./p3r-persona";
import { RequestsCard } from "./p3r-requests";
import { SavesCard } from "./p3r-saves";
import { MoonCard, TodayCard } from "./p3r-sky";
import { TartarusCard } from "./p3r-tartarus";
import { p3rWidget } from "./p3r-widget";

export const P3RHeroWidget = p3rWidget({
  type: "g_p3r_hero",
  sizes: ["3x1", "2x1", "4x1"],
  Card: HeroCard,
});
export const P3RTodayWidget = p3rWidget({
  type: "g_p3r_today",
  sizes: ["2x1", "1x1"],
  Card: TodayCard,
});
export const P3RLinksWidget = p3rWidget({
  type: "g_p3r_links",
  sizes: ["3x2", "2x2", "4x2"],
  Card: LinksCard,
});
export const P3RCompendiumWidget = p3rWidget({
  type: "g_p3r_compendium",
  sizes: ["1x1", "2x1"],
  Card: CompendiumCard,
});
export const P3RSocialWidget = p3rWidget({
  type: "g_p3r_social",
  sizes: ["2x2", "3x1"],
  Card: SocialCard,
});
export const P3RItemsWidget = p3rWidget({
  type: "g_p3r_items",
  sizes: ["1x1", "2x1"],
  Card: ItemsCard,
});
export const P3RPartyWidget = p3rWidget({
  type: "g_p3r_party",
  sizes: ["2x2", "3x2"],
  Card: PartyCard,
});
export const P3RPersonaWidget = p3rWidget({
  type: "g_p3r_persona",
  sizes: ["2x3", "4x2"],
  Card: PersonaCard,
});
export const P3RCalendarWidget = p3rWidget({
  type: "g_p3r_calendar",
  sizes: ["2x2"],
  Card: CalendarCard,
});
export const P3RMoonWidget = p3rWidget({
  type: "g_p3r_moon",
  sizes: ["1x1", "2x1"],
  Card: MoonCard,
});
export const P3RSavesWidget = p3rWidget({
  type: "g_p3r_saves",
  sizes: ["4x2"],
  Card: SavesCard,
});
export const P3RRequestsWidget = p3rWidget({
  type: "g_p3r_requests",
  sizes: ["4x2"],
  Card: RequestsCard,
});
export const P3RTartarusWidget = p3rWidget({
  type: "g_p3r_tartarus",
  sizes: ["4x2"],
  Card: TartarusCard,
});
