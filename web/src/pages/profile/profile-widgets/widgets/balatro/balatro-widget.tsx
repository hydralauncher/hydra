import {
  createContext,
  useContext,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
} from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import { userProfileContext } from "@renderer/context";
import { widgetSizes } from "../../layout/layout-rules";
import { WidgetEmpty } from "../widget-empty";
import type { WidgetProps } from "../widget-props";
import { useBalatroArt, type BalatroArt } from "./balatro-assets";
import { decorate, juice, prefersReducedMotion } from "./balatro-motion";
import { useBalatroText, type BalatroText } from "./balatro-text";
import type { BalatroWidgetType } from "./balatro-types";
import { useBalatroTip } from "./balatro-tip-layer";
import { isUsableSlot } from "./balatro-data";
import { defaultBalatroSlot, readBalatroSlot } from "./balatro-settings-model";
import { useBalatroSection, useBalatroSlots } from "./use-balatro";
import "../widget-text.scss";
import "./balatro.scss";

const MAX_SCALE = 1.6;
const SCALE_EPSILON = 0.0005;
const ROW_PX = 168;
const MIN_COLUMN_PX = 212;
const GAP_PX = 16;

const designSpan = (cells: number, unit: number) =>
  cells * unit + (cells - 1) * GAP_PX;
const COUNT_UP_MS = 900;
const SEEN_THRESHOLD = 0.35;
const FLOAT_STEP = 200;
const FLOAT_SPEED = 2.666;
const TITLE_JUICE = { amount: 0.12, rotation: 0.02 };

const SeenContext = createContext(false);

const layoutSizeFor = (type: string, size: BalatroSize): BalatroSize => {
  const sizes = widgetSizes(type);
  if (sizes.length === 0) return size;
  if (sizes.some(([w, h]) => w === size.w && h === size.h)) return size;
  const sameHeight = sizes
    .filter(([, h]) => h === size.h)
    .sort(([a], [b]) => a - b);
  const [w, h] = sameHeight[0] ?? sizes[0];
  return { w, h };
};

export interface BalatroSize {
  w: number;
  h: number;
}

export interface BalatroView {
  size: BalatroSize;
  data: Record<string, unknown>;
  art: BalatroArt;
  text: BalatroText;
}

export function Float({ text }: Readonly<{ text: string }>) {
  let index = 0;
  const seen = new Map<string, number>();
  return (
    <>
      {Array.from(text).map((char) => {
        if (char === " ") return " ";
        const delay = -(((FLOAT_STEP * index++) % (2 * Math.PI)) / FLOAT_SPEED);
        const copy = (seen.get(char) ?? 0) + 1;
        seen.set(char, copy);
        return (
          <span
            key={`${char}:${copy}`}
            className="bal-fl"
            style={{ animationDelay: `${delay.toFixed(3)}s` }}
          >
            {char}
          </span>
        );
      })}
    </>
  );
}

export function CountUp({
  value,
  format,
  suffix = "",
}: Readonly<{
  value: number;
  format: (value: number) => string;
  suffix?: string;
}>) {
  const seen = useContext(SeenContext);
  const [shown, setShown] = useState(() =>
    prefersReducedMotion() ? value : 0
  );

  useEffect(() => {
    if (!seen || prefersReducedMotion()) {
      setShown(seen || prefersReducedMotion() ? value : 0);
      return;
    }
    const start = performance.now();
    let frame = 0;
    const step = (now: number) => {
      const progress = Math.min(1, (now - start) / COUNT_UP_MS);
      const eased = 1 - (1 - progress) ** 3;
      setShown(Math.round(value * eased));
      if (progress < 1) frame = requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  }, [seen, value]);

  return (
    <>
      {format(shown)}
      {suffix}
    </>
  );
}

interface PanelProps {
  title?: string;
  subtitle?: string;
  color?: string;
  variant?: "mini" | "strip";
  className?: string;
  children: ReactNode;
}

export function Panel({
  title,
  subtitle,
  color,
  variant,
  className,
  children,
}: Readonly<PanelProps>) {
  const seen = useContext(SeenContext);
  return (
    <div
      className={cn("bal-wp", variant && `bal-wp--${variant}`, className, {
        "bal-seen": seen,
      })}
    >
      {title && (
        <div
          className="bal-wt"
          style={color ? ({ "--c": color } as CSSProperties) : undefined}
        >
          <Float text={title} />
        </div>
      )}
      {subtitle && <div className="bal-ws">{subtitle}</div>}
      {children}
    </div>
  );
}

function BalatroFit({
  isEditing,
  size,
  children,
}: Readonly<{ isEditing: boolean; size: BalatroSize; children: ReactNode }>) {
  const outerRef = useRef<HTMLDivElement>(null);
  const boxRef = useRef<HTMLDivElement>(null);
  const [fit, setFit] = useState<{ k: number; w: number; h: number } | null>(
    null
  );
  const [seen, setSeen] = useState(false);

  const designHeight = designSpan(size.h, ROW_PX);
  const designWidth = designSpan(size.w, MIN_COLUMN_PX);

  useLayoutEffect(() => {
    const outer = outerRef.current;
    if (!outer) return;
    const measure = () => {
      const width = outer.clientWidth;
      const height = outer.clientHeight;
      if (!width || !height) return;
      const k = Math.min(width / designWidth, height / designHeight, MAX_SCALE);
      setFit((current) =>
        current &&
        Math.abs(current.k - k) < SCALE_EPSILON &&
        current.w === width &&
        current.h === height
          ? current
          : { k, w: width, h: height }
      );
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(outer);
    return () => observer.disconnect();
  }, [designWidth, designHeight]);

  useEffect(() => {
    const outer = outerRef.current;
    if (!outer || seen) return;
    if (prefersReducedMotion() || typeof IntersectionObserver === "undefined") {
      setSeen(true);
      return;
    }
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          observer.disconnect();
          requestAnimationFrame(() => setSeen(true));
        }
      },
      { threshold: SEEN_THRESHOLD }
    );
    observer.observe(outer);
    return () => observer.disconnect();
  }, [seen]);

  useEffect(() => {
    if (!seen || !outerRef.current) return;
    outerRef.current
      .querySelectorAll<HTMLElement>(".bal-wt")
      .forEach((title) =>
        juice(title, TITLE_JUICE.amount, TITLE_JUICE.rotation)
      );
  }, [seen]);

  useEffect(() => {
    if (boxRef.current) decorate(boxRef.current);
  });

  const { handlers, layer } = useBalatroTip(outerRef, isEditing);

  return (
    <div
      ref={outerRef}
      className={cn("bal-fit", { "bal-fit--editing": isEditing })}
      {...handlers}
    >
      <div
        ref={boxRef}
        className={cn("bal-fit__box", { "bal-fit__box--measuring": !fit })}
        style={
          fit
            ? {
                width: fit.w / fit.k,
                height: fit.h / fit.k,
                transform: `scale(${fit.k})`,
              }
            : undefined
        }
      >
        <SeenContext.Provider value={seen}>{children}</SeenContext.Provider>
      </div>
      {layer}
    </div>
  );
}

interface BalatroWidgetProps extends WidgetProps {
  type: BalatroWidgetType;
  render: (view: BalatroView) => ReactNode;
}

export function BalatroWidget({
  widgetId,
  settings,
  size,
  isEditing,
  type,
  render,
}: Readonly<BalatroWidgetProps>) {
  const { t } = useTranslation("user_profile");
  const { isMe } = useContext(userProfileContext);
  const { section, pending } = useBalatroSection(widgetId, settings, type);
  const slotsInfo = useBalatroSlots();
  const art = useBalatroArt(section?.assetsBaseUrl ?? "");
  const text = useBalatroText();

  if (!section) {
    if (pending) return <div className="bal-fit" />;
    const slots = slotsInfo?.slots ?? null;
    const wanted =
      readBalatroSlot(settings) ??
      defaultBalatroSlot(slots, slotsInfo?.active ?? null);
    const usable = Boolean(
      slots?.some((info) => info.slot === wanted && isUsableSlot(info))
    );
    return (
      <WidgetEmpty
        label={t(`widget_${type}_name`)}
        text={t(
          isEditing && usable
            ? "widget_bal_empty_after_save"
            : "widget_bal_empty_no_stats"
        )}
      />
    );
  }

  if (section.state !== "ok" || !section.data) {
    const slot = section.slot ?? 1;
    let message = t("widget_bal_empty_no_stats");
    if (section.state === "hidden") message = t("widget_bal_empty_hidden");
    else if (isMe && section.state === "unlock-all") {
      message = t("widget_bal_empty_unlock_all_owner", { slot });
    } else if (isMe) {
      message = t("widget_bal_empty_no_stats_owner", { slot });
    }
    return <WidgetEmpty label={t(`widget_${type}_name`)} text={message} />;
  }

  if (!art) return <div className="bal-fit" />;

  const layoutSize = layoutSizeFor(type, size);
  return (
    <BalatroFit isEditing={isEditing} size={layoutSize}>
      {render({ data: section.data, art, text, size: layoutSize })}
    </BalatroFit>
  );
}
