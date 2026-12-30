import { createStatsWidget, type StatsView } from "../slot-game/stats-widget";
import {
  hasNames,
  useGeometryDashNames,
  type GeometryDashNames,
} from "./geometry-dash-names";
import type { GeometryDashWidgetType } from "./geometry-dash-types";
import "./geometry-dash.scss";

export type GeometryDashView = StatsView<GeometryDashNames>;

export const geometryDashWidget = createStatsWidget<
  GeometryDashWidgetType,
  GeometryDashNames
>({ name: "geometry-dash", useNames: useGeometryDashNames, hasNames });
