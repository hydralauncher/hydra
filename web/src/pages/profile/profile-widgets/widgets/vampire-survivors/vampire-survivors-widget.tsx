import { createStatsWidget, type StatsView } from "../slot-game/stats-widget";
import {
  hasNames,
  useVampireSurvivorsNames,
  type VampireSurvivorsNames,
} from "./vampire-survivors-names";
import type { VampireSurvivorsWidgetType } from "./vampire-survivors-types";
import "./vampire-survivors.scss";

export type VampireSurvivorsView = StatsView<VampireSurvivorsNames>;

export const vampireSurvivorsWidget = createStatsWidget<
  VampireSurvivorsWidgetType,
  VampireSurvivorsNames
>({
  name: "vampire-survivors",
  useNames: useVampireSurvivorsNames,
  hasNames,
});
