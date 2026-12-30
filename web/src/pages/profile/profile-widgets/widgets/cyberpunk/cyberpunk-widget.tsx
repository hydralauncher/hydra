import { createContext } from "react";
import type { WidgetProps } from "../widget-props";
import { createStatsWidget, type StatsView } from "../slot-game/stats-widget";
import {
  hasNames,
  useCyberpunkNames,
  type CyberpunkNames,
} from "./cyberpunk-names";
import type { CyberpunkWidgetType } from "./cyberpunk-types";
import "./cyberpunk-design.scss";
import "./cyberpunk.scss";

export type CyberpunkView = StatsView<CyberpunkNames>;

const statsWidget = createStatsWidget<CyberpunkWidgetType, CyberpunkNames>({
  name: "cyberpunk",
  useNames: useCyberpunkNames,
  hasNames,
});

export const CyberpunkCell = createContext<Pick<
  WidgetProps,
  "size" | "settings"
> | null>(null);

export const cyberpunkWidget = <T,>(
  spec: Parameters<typeof statsWidget<T>>[0]
) => {
  const Card = statsWidget(spec);
  return function CyberpunkWidget(props: Readonly<WidgetProps>) {
    return (
      <CyberpunkCell.Provider value={props}>
        <Card {...props} />
      </CyberpunkCell.Provider>
    );
  };
};
