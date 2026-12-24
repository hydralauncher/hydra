import { createStatsWidget, type StatsView } from "../slot-game/stats-widget";
import { hasNames, useDaveNames, type DaveNames } from "./dave-names";
import type { DaveWidgetType } from "./dave-types";
import "./dave.scss";

export type DaveView = StatsView<DaveNames>;

export const daveWidget = createStatsWidget<DaveWidgetType, DaveNames>({
  name: "dave",
  useNames: useDaveNames,
  hasNames,
});
