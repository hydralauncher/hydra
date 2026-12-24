import {
  useContext,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import cn from "classnames";
import { userProfileContext } from "@renderer/context";
import { safeAssetBase } from "../slot-game/asset-base";
import { WidgetEmpty } from "../widget-empty";
import type { WidgetProps } from "../widget-props";
import { readRe4Slot } from "./re4-settings-model";
import { useRe4Text, type Re4Text } from "./re4-text";
import type { Re4WidgetType } from "./re4-types";
import { useRe4Section } from "./use-re4";
import "../widget-text.scss";
import "@fontsource/courier-prime/400.css";
import "@fontsource/courier-prime/400-italic.css";
import "@fontsource/courier-prime/700-italic.css";
import "./re4.scss";

const ROW_PX = 168;
const COLUMN_PX = 250;
const GAP_PX = 16;
const MAX_SCALE = 1.6;
const SCALE_EPSILON = 0.0005;

const span = (cells: number, unit: number) =>
  cells * unit + (cells - 1) * GAP_PX;

export interface Re4Box {
  w: number;
  h: number;
}

export interface Re4View {
  box: Re4Box;
  scale: number;
  isSmall: boolean;
  isMe: boolean;
  isEditing: boolean;
  data: Record<string, unknown>;
  art: (path: string) => string;
  text: Re4Text;
}

function Re4Fit({
  isSmall,
  isEditing,
  children,
}: Readonly<{
  isSmall: boolean;
  isEditing: boolean;
  children: (box: Re4Box, scale: number) => ReactNode;
}>) {
  const ref = useRef<HTMLDivElement>(null);
  const [fit, setFit] = useState<(Re4Box & { k: number }) | null>(null);
  const cells = isSmall ? 1 : 2;

  useLayoutEffect(() => {
    const outer = ref.current;
    if (!outer) return;
    const measure = () => {
      const width = outer.clientWidth;
      const height = outer.clientHeight;
      if (!width || !height) return;
      const k = Math.min(
        width / span(cells, COLUMN_PX),
        height / span(cells, ROW_PX),
        MAX_SCALE
      );
      const next = { k, w: width / k, h: height / k };
      setFit((current) =>
        current &&
        Math.abs(current.k - next.k) < SCALE_EPSILON &&
        Math.abs(current.w - next.w) < 1 &&
        Math.abs(current.h - next.h) < 1
          ? current
          : next
      );
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(outer);
    return () => observer.disconnect();
  }, [cells]);

  return (
    <div ref={ref} className={cn("re4-fit", { "re4-fit--editing": isEditing })}>
      {fit && (
        <div
          className="re4-fit__box"
          inert={isEditing}
          style={{ width: fit.w, height: fit.h, transform: `scale(${fit.k})` }}
        >
          {children({ w: fit.w, h: fit.h }, fit.k)}
        </div>
      )}
    </div>
  );
}

interface Re4WidgetProps extends WidgetProps {
  type: Re4WidgetType;
  render: (view: Re4View) => ReactNode;
}

export function Re4Widget({
  widgetId,
  settings,
  size,
  isEditing,
  type,
  render,
}: Readonly<Re4WidgetProps>) {
  const { isMe } = useContext(userProfileContext);
  const text = useRe4Text();
  const { section, pending, unsaved } = useRe4Section(
    widgetId,
    settings,
    type,
    isEditing
  );
  const { t } = text;
  const label = t(`widget_${type}_name`);

  if (!section) {
    if (pending) return <div className="re4-fit" />;
    return (
      <WidgetEmpty
        label={label}
        text={t(
          unsaved ? "widget_re4_empty_after_save" : "widget_re4_empty_no_stats"
        )}
      />
    );
  }

  const { data, state } = section;
  const slot = readRe4Slot(settings);
  if (state !== "ok" || !data) {
    let message = t("widget_re4_empty_no_stats");
    if (state === "hidden") message = t("widget_re4_empty_hidden");
    else if (isMe && slot !== null) {
      message = t("widget_re4_empty_no_slot_owner", { slot });
    } else if (isMe) message = t("widget_re4_empty_no_stats_owner");
    return <WidgetEmpty label={label} text={message} />;
  }

  const base = safeAssetBase(section.assetsBaseUrl);
  const isSmall = size.h === 1;
  return (
    <Re4Fit isSmall={isSmall} isEditing={isEditing}>
      {(box, scale) =>
        render({
          box,
          scale,
          isSmall,
          isMe,
          isEditing,
          data,
          text,
          art: (path) => `${base}/${path}`,
        })
      }
    </Re4Fit>
  );
}
