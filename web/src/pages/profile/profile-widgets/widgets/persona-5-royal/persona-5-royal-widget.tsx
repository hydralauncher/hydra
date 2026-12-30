import { createStatsWidget, type StatsView } from "../slot-game/stats-widget";
import {
  hasNames,
  usePersona5RoyalNames,
  type Persona5RoyalNames,
} from "./persona-5-royal-names";
import type { Persona5RoyalWidgetType } from "./persona-5-royal-types";
import "./persona-5-royal.scss";

export type Persona5RoyalView = StatsView<Persona5RoyalNames>;

export const persona5RoyalWidget = createStatsWidget<
  Persona5RoyalWidgetType,
  Persona5RoyalNames
>({
  name: "persona-5-royal",
  useNames: usePersona5RoyalNames,
  hasNames,
});
