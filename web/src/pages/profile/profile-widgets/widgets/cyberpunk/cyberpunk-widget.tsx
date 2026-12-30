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

type CyberpunkSpec<T> = Parameters<typeof statsWidget<T>>[0] & {
  minWidth?: (size: WidgetProps["size"]) => number;
};

function fitted<T>(spec: CyberpunkSpec<T>, size: WidgetProps["size"]) {
  return (value: T, view: CyberpunkView) => {
    const min = spec.minWidth?.(size) ?? 0;
    if (view.box.w >= min) return spec.render(value, view);
    const scale = view.box.w / min;
    const box = { w: min, h: view.box.h / scale };
    return (
      <div
        className="cp-shrink"
        style={{ width: box.w, height: box.h, transform: `scale(${scale})` }}
      >
        {spec.render(value, { ...view, box })}
      </div>
    );
  };
}

export const cyberpunkWidget = <T,>(spec: CyberpunkSpec<T>) => {
  const cards = new Map<string, ReturnType<typeof statsWidget<T>>>();
  const cardFor = (size: WidgetProps["size"]) => {
    const key = `${size.w}x${size.h}`;
    let card = cards.get(key);
    if (!card) {
      card = statsWidget({ ...spec, render: fitted(spec, size) });
      cards.set(key, card);
    }
    return card;
  };
  return function CyberpunkWidget(props: Readonly<WidgetProps>) {
    const Card = cardFor(props.size);
    return (
      <CyberpunkCell.Provider value={props}>
        <Card {...props} />
      </CyberpunkCell.Provider>
    );
  };
};
