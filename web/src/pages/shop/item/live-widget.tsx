import { useEffect, useMemo, useRef, useState } from "react";
import cn from "classnames";
import {
  ROW_GAP,
  ROW_HEIGHT,
} from "@renderer/pages/profile/profile-widgets/canvas/canvas-constants";
import {
  DEFAULT_HIGHLIGHT_COLOR,
  type LayoutWidget,
  type WidgetType,
} from "@renderer/pages/profile/profile-widgets/layout/layout-document";
import type { OverviewResponse } from "@renderer/pages/profile/profile-widgets/layout/overview-api";
import { widgetSpec } from "@renderer/pages/profile/profile-widgets/registry/widget-registry";
import { HighlightContext } from "@renderer/pages/profile/profile-widgets/widgets/highlight-context";
import {
  createOverviewSeed,
  OverviewSeedContext,
} from "@renderer/pages/profile/profile-widgets/widgets/overview-seed";
import { usePreviewedWidget } from "@renderer/pages/profile/profile-widgets/widgets/use-previewed-widget";
import { TabSkeleton } from "@renderer/pages/profile/profile-content/showcase/tab-skeleton";
import "@renderer/pages/profile/profile-widgets/canvas/widget-frame.scss";
import "./live-widget.scss";

const COLUMN_WIDTH = 296;

const spanWidth = (columns: number) =>
  columns * COLUMN_WIDTH + (columns - 1) * ROW_GAP;

const spanHeight = (rows: number) => rows * ROW_HEIGHT + (rows - 1) * ROW_GAP;

interface LiveWidgetProps {
  type: WidgetType;
  overview: OverviewResponse;
  ownerId: string;
}

function LiveWidgetBody({ widget }: Readonly<{ widget: LayoutWidget }>) {
  const { shown } = usePreviewedWidget(widget, true);
  const { Component, flush, usesHighlight } = widgetSpec(widget.type);

  if (!Component || !shown) {
    return <TabSkeleton count={1} shapeClassName="shop-live__skeleton" />;
  }
  return (
    <article
      className={cn("widget-frame", {
        "widget-frame--flush": flush,
        "widget-frame--highlight": usesHighlight,
      })}
    >
      <Component
        widgetId={shown.id}
        settings={shown.settings}
        size={shown.size}
        savedWidth={shown.size.w}
        isEditing={false}
      />
    </article>
  );
}

export function LiveWidget({
  type,
  overview,
  ownerId,
}: Readonly<LiveWidgetProps>) {
  const boxRef = useRef<HTMLDivElement>(null);
  const [room, setRoom] = useState(0);

  const widget = useMemo<LayoutWidget>(() => {
    const spec = widgetSpec(type);
    const [w, h] = spec.sizes[0];
    return {
      id: `shop-${type}`,
      type,
      pos: { col: 1, row: 1 },
      size: { w, h },
      settingsVersion: 1,
      settings: { ...spec.defaultSettings },
    };
  }, [type]);
  const seed = useMemo(
    () => createOverviewSeed(overview, [widget], ownerId),
    [overview, ownerId, widget]
  );

  useEffect(() => {
    const box = boxRef.current;
    if (!box) return undefined;
    const observer = new ResizeObserver(([entry]) =>
      setRoom(entry.contentRect.width)
    );
    observer.observe(box);
    return () => observer.disconnect();
  }, []);

  const width = spanWidth(widget.size.w);
  const height = spanHeight(widget.size.h);
  const scale = Math.min(1, room / width);

  return (
    <div ref={boxRef} className="shop-live" style={{ height: height * scale }}>
      {room > 0 && (
        <div
          className="shop-live__stage"
          style={{
            width,
            height,
            transform: `translateX(-50%) scale(${scale})`,
          }}
          inert
        >
          <HighlightContext.Provider
            value={overview.highlightColor ?? DEFAULT_HIGHLIGHT_COLOR}
          >
            <OverviewSeedContext.Provider value={seed}>
              <LiveWidgetBody widget={widget} />
            </OverviewSeedContext.Provider>
          </HighlightContext.Provider>
        </div>
      )}
    </div>
  );
}
