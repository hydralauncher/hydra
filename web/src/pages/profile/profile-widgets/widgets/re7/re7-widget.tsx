import {
  useContext,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
  type RefObject,
} from "react";
import cn from "classnames";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { userProfileContext } from "@renderer/context";
import { useGameArt, type GameArt } from "../slot-game/game-art";
import type { SlotSection } from "../slot-game/slot-section";
import { WidgetEmpty } from "../widget-empty";
import type { WidgetProps } from "../widget-props";
import { hasAnchors, useRe7Anchors, type Anchor } from "./re7-anchors";
import { pickLayout, type LayoutBox, type Re7Box } from "./re7-layout";
import type { Re7WidgetType } from "./re7-types";
import { useRe7Section } from "./use-re7";
import "../widget-text.scss";
import "./re7.scss";

export interface Re7Text {
  t: TFunction<"user_profile">;
  number: (value: number) => string;
}

export interface Re7View {
  /** The room the layout has, which is its own size unless it is fluid. */
  box: Re7Box;
  art: GameArt;
  anchors: Record<string, Anchor>;
  text: Re7Text;
}

export interface Re7Layout<T> extends LayoutBox {
  render: (value: T, view: Re7View) => ReactNode;
}

interface Re7WidgetSpec<T> {
  type: Re7WidgetType;
  /** The card lays out objects of the game, so it needs their sizes. */
  hasProps?: boolean;
  /** The card holds a button, so its parts are not one picture. */
  hasButton?: boolean;
  /** What the card shows, or null when the player has nothing to show yet. */
  read: (data: Record<string, unknown>) => T | null;
  /** The card in one sentence, for screen readers. */
  summary: (value: T, text: Re7Text) => string;
  /** For each size, the largest first. */
  layouts: readonly Re7Layout<T>[];
}

function useRe7Text(): Re7Text {
  const { t, i18n } = useTranslation("user_profile");
  return useMemo(() => {
    const format = new Intl.NumberFormat(i18n.language, {
      maximumFractionDigits: 0,
    });
    return { t, number: (value: number) => format.format(value) };
  }, [t, i18n.language]);
}

function useBoxSize(ref: RefObject<HTMLElement | null>): Re7Box | null {
  const [box, setBox] = useState<Re7Box | null>(null);
  useLayoutEffect(() => {
    const element = ref.current;
    if (!element) return;
    const measure = () => {
      const { clientWidth: w, clientHeight: h } = element;
      if (!w || !h) return;
      setBox((current) =>
        current?.w === w && current.h === h ? current : { w, h }
      );
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, [ref]);
  return box;
}

/** Draws the best layout in the middle, with its scene up to every edge. */
function Re7Stage<T>({
  className,
  layouts,
  isEditing,
  role,
  label,
  children,
}: Readonly<{
  className: string;
  layouts: readonly Re7Layout<T>[];
  isEditing: boolean;
  role: "img" | "group";
  label: string;
  children: (layout: Re7Layout<T>, box: Re7Box) => ReactNode;
}>) {
  const ref = useRef<HTMLDivElement>(null);
  const size = useBoxSize(ref);
  let content: ReactNode = null;
  if (size) {
    const { layout, scale } = pickLayout(layouts, size);
    const full = { w: size.w / scale, h: size.h / scale };
    const box = layout.isFluid ? full : { w: layout.w, h: layout.h };
    const edge = { x: (full.w - box.w) / 2, y: (full.h - box.h) / 2 };
    content = (
      <div
        className="re7-stage"
        role={role}
        aria-label={label}
        inert={isEditing}
        style={
          {
            left: edge.x * scale,
            top: edge.y * scale,
            width: box.w,
            height: box.h,
            transform: `scale(${scale})`,
            "--re7-edge-x": `${edge.x}px`,
            "--re7-edge-y": `${edge.y}px`,
          } as CSSProperties
        }
      >
        {children(layout, box)}
      </div>
    );
  }
  return (
    <div ref={ref} className={cn("re7-fit", className)}>
      {content}
    </div>
  );
}

function Re7Card<T>({
  spec,
  section,
  isEditing,
}: Readonly<{
  spec: Re7WidgetSpec<T>;
  section: SlotSection & { data: Record<string, unknown> };
  isEditing: boolean;
}>) {
  const text = useRe7Text();
  const art = useGameArt(section.assetsBaseUrl);
  const table = useRe7Anchors(section.assetsBaseUrl);
  const className = `re7-fit--${spec.type.slice("g_re7_".length)}`;
  if (!art || !table) return <div className={cn("re7-fit", className)} />;
  if (spec.hasProps && !hasAnchors(table)) {
    return (
      <WidgetEmpty
        label={text.t(`widget_${spec.type}_name`)}
        text={text.t("widget_re7_empty_not_loaded")}
      />
    );
  }

  const value = spec.read(section.data);
  if (value === null) {
    return (
      <WidgetEmpty
        label={text.t(`widget_${spec.type}_name`)}
        text={text.t("widget_re7_empty_record")}
      />
    );
  }
  return (
    <Re7Stage
      className={className}
      layouts={spec.layouts}
      isEditing={isEditing}
      role={spec.hasButton ? "group" : "img"}
      label={spec.summary(value, text)}
    >
      {(layout, box) =>
        layout.render(value, { box, art, anchors: table.anchors, text })
      }
    </Re7Stage>
  );
}

export function re7Widget<T>(spec: Re7WidgetSpec<T>) {
  return function Re7Widget({
    widgetId,
    settings,
    isEditing,
  }: Readonly<WidgetProps>) {
    const { isMe } = useContext(userProfileContext);
    const { t } = useTranslation("user_profile");
    const { section, pending, unsaved } = useRe7Section(
      widgetId,
      settings,
      spec.type,
      isEditing
    );
    const label = t(`widget_${spec.type}_name`);

    if (!section) {
      if (pending) return <div className="re7-fit" />;
      return (
        <WidgetEmpty
          label={label}
          text={t(
            unsaved
              ? "widget_re7_empty_after_save"
              : "widget_re7_empty_no_stats"
          )}
        />
      );
    }

    const { data, state } = section;
    if (state !== "ok" || !data) {
      let message = t("widget_re7_empty_no_stats");
      if (state === "hidden") message = t("widget_re7_empty_hidden");
      else if (isMe) message = t("widget_re7_empty_no_stats_owner");
      return <WidgetEmpty label={label} text={message} />;
    }
    return (
      <Re7Card
        spec={spec}
        section={{ ...section, data }}
        isEditing={isEditing}
      />
    );
  };
}
