import { createStatsWidget, type StatsView } from "../slot-game/stats-widget";
import { hasNames, useEts2Names, type Ets2Names } from "./ets2-names";
import type { Ets2WidgetType } from "./ets2-types";
import "./ets2.scss";

export type Ets2View = StatsView<Ets2Names>;

export const ets2Widget = createStatsWidget<Ets2WidgetType, Ets2Names>({
  name: "euro-truck-simulator-2",
  useNames: useEts2Names,
  hasNames,
});
