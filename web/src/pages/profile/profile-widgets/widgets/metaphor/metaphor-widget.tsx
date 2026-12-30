import { useContext, useRef, type CSSProperties, type ReactNode } from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import { userProfileContext } from "@renderer/context";
import type { WidgetProps } from "../widget-props";
import { WidgetEmpty } from "../widget-empty";
import { useElementSize } from "../use-element-size";
import { useGameArt } from "../slot-game/game-art";
import { useGameTip } from "../slot-game/game-tip-layer";
import { useStatsSection } from "../slot-game/stats-section";
import { useFitScale } from "../slot-game/use-fit-scale";
import { hasText, useMetaphorText } from "./metaphor-text";
import type { MetaphorWidgetType } from "./metaphor-types";
import type { Box, MetaphorView } from "./metaphor-view";
import { useMetaphorFit, useWobble } from "./metaphor-effects";
import "../widget-text.scss";
import "./metaphor.scss";

const MAX_SCALE = 1.6;
const TIP_CLASSES = { host: "mf-host", tip: "mf-tip", layer: "mf-layer" };

export interface Variant {
  name: string;
  w: number;
  h: number;
}

export interface MetaphorSpec<T> {
  type: MetaphorWidgetType;
  variant: (size: WidgetProps["size"], width: number) => Variant;
  read: (data: Record<string, unknown>) => T;
  summary: (value: T, view: MetaphorView) => string;
  render: (value: T, view: MetaphorView) => ReactNode;
  hasControls?: boolean;
}

const cssUrl = (url: string | undefined) =>
  url ? `url(${JSON.stringify(url)})` : "none";

const artVars = (view: Omit<MetaphorView, "box">): CSSProperties =>
  ({
    "--mf-bgp": cssUrl(view.art.src("bg")),
    "--mf-gu": cssUrl(view.art.src("g")),
    "--mf-bg8": cssUrl(view.art.src("bg8")),
    "--mf-bp8": cssUrl(view.art.src("bp8")),
    "--mf-wp1": cssUrl(view.art.src("wp1")),
    "--mf-wp2": cssUrl(view.art.src("wp2")),
  }) as CSSProperties;

function Wobble() {
  return (
    <svg className="mf-defs" width="0" height="0" aria-hidden="true">
      <filter id="mf-wob" x="-10%" y="-10%" width="120%" height="120%">
        <feTurbulence
          className="mf-wob-noise"
          type="fractalNoise"
          baseFrequency="0.035"
          numOctaves="2"
          seed="1"
        />
        <feDisplacementMap in="SourceGraphic" scale="4" />
      </filter>
    </svg>
  );
}

function Stage<T>({
  spec,
  value,
  view,
  variant,
}: Readonly<{
  spec: MetaphorSpec<T>;
  value: T;
  view: Omit<MetaphorView, "box" | "variant">;
  variant: Variant;
}>) {
  const outer = useRef<HTMLDivElement>(null);
  const card = useRef<HTMLDivElement>(null);
  const fit = useFitScale(outer, variant.w, variant.h, MAX_SCALE);
  const box: Box | null = fit ? { w: fit.w / fit.k, h: fit.h / fit.k } : null;
  const tip = useGameTip(outer, view.isEditing, TIP_CLASSES);
  useMetaphorFit(card);
  useWobble();

  const full = box ? { ...view, box, variant: variant.name } : null;
  return (
    <div ref={outer} className="mf-fit" {...tip.handlers}>
      {full && fit && (
        <div
          ref={card}
          className="mf-card"
          data-width={variant.w}
          inert={view.isEditing}
          role={spec.hasControls ? "group" : "img"}
          aria-label={spec.summary(value, full)}
          style={{
            ...artVars(full),
            width: full.box.w,
            height: full.box.h,
            transform: `scale(${fit.k})`,
          }}
        >
          <Wobble />
          {spec.render(value, full)}
        </div>
      )}
      {tip.layer}
    </div>
  );
}

function Card<T>({
  spec,
  data,
  assetsBaseUrl,
  size,
  isEditing,
}: Readonly<{
  spec: MetaphorSpec<T>;
  data: Record<string, unknown>;
  assetsBaseUrl: string;
  size: WidgetProps["size"];
  isEditing: boolean;
}>) {
  const { t, i18n } = useTranslation("user_profile");
  const art = useGameArt(assetsBaseUrl);
  const text = useMetaphorText(assetsBaseUrl);
  const [measure, outer] = useElementSize<HTMLDivElement>();

  if (art && text && (!hasText(text) || !art.item("bg"))) {
    return (
      <WidgetEmpty
        label={t(`widget_${spec.type}_name`)}
        text={t("widget_metaphor_empty_not_loaded")}
      />
    );
  }

  const format = new Intl.NumberFormat(i18n.language, {
    maximumFractionDigits: 0,
  });
  return (
    <div ref={measure} className={cn("mf-host-box")}>
      {art && text && outer.width > 0 && (
        <Stage
          spec={spec}
          value={spec.read(data)}
          variant={spec.variant(size, outer.width)}
          view={{
            art,
            data: text,
            t,
            isPt: i18n.language.startsWith("pt"),
            isEditing,
            number: (number: number) => format.format(number),
          }}
        />
      )}
    </div>
  );
}

export function metaphorWidget<T>(spec: MetaphorSpec<T>) {
  return function MetaphorWidget({
    widgetId,
    settings,
    size,
    isEditing,
  }: Readonly<WidgetProps>) {
    const { isMe } = useContext(userProfileContext);
    const { t } = useTranslation("user_profile");
    const { section, pending, unsaved } = useStatsSection(
      widgetId,
      settings,
      spec.type,
      isEditing
    );
    const label = t(`widget_${spec.type}_name`);

    if (!section) {
      if (pending) return <div className="mf-host-box" />;
      return (
        <WidgetEmpty
          label={label}
          text={t(
            unsaved
              ? "widget_metaphor_empty_after_save"
              : "widget_metaphor_empty_no_stats"
          )}
        />
      );
    }

    const { data, state } = section;
    if (state !== "ok" || !data) {
      let message = t("widget_metaphor_empty_no_stats");
      if (state === "hidden") message = t("widget_metaphor_empty_hidden");
      else if (isMe) message = t("widget_metaphor_empty_no_stats_owner");
      return <WidgetEmpty label={label} text={message} />;
    }
    return (
      <Card
        spec={spec}
        data={data}
        assetsBaseUrl={section.assetsBaseUrl}
        size={size}
        isEditing={isEditing}
      />
    );
  };
}
