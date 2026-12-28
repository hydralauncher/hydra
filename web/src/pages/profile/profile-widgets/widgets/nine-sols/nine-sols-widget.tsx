import { createStatsWidget, type StatsView } from "../slot-game/stats-widget";
import {
  hasNames,
  useNineSolsNames,
  type NineSolsNames,
} from "./nine-sols-names";
import type { NineSolsWidgetType } from "./nine-sols-types";
import "./nine-sols.scss";

export type NineSolsView = StatsView<NineSolsNames>;

export const nineSolsWidget = createStatsWidget<
  NineSolsWidgetType,
  NineSolsNames
>({ name: "nine-sols", useNames: useNineSolsNames, hasNames });
