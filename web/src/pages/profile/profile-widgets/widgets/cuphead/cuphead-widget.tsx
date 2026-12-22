import {
  createContext,
  useContext,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import { userProfileContext } from "@renderer/context";
import { widgetSizes } from "../../layout/layout-rules";
import { WidgetEmpty } from "../widget-empty";
import type { WidgetProps } from "../widget-props";
import { useGameArt, type GameArt } from "../slot-game/game-art";
import { useGameTip } from "../slot-game/game-tip-layer";
import { useFitScale } from "../slot-game/use-fit-scale";
import { useCupheadText, type CupheadText } from "./cuphead-text";
import type { CupheadWidgetType } from "./cuphead-types";
import { useCupheadSection } from "./use-cuphead";
import "../widget-text.scss";
import "./cuphead.scss";

const MAX_SCALE = 1.2;
const ROW_PX = 168;
const COLUMN_PX = 276;
const GAP_PX = 16;
const SEEN_THRESHOLD = 0.35;
const CUPHEAD_TIP = { host: "cup-tw", tip: "cup-tp", layer: "cup-tip-layer" };

const designSpan = (cells: number, unit: number) =>
  cells * unit + (cells - 1) * GAP_PX;

export interface CupheadSize {
  w: number;
  h: number;
}

export interface CupheadView {
  size: CupheadSize;
  slot: number;
  data: Record<string, unknown>;
  art: GameArt;
  text: CupheadText;
}

const SeenContext = createContext(false);

export const useCupheadSeen = () => useContext(SeenContext);

const prefersReducedMotion = () =>
  typeof window !== "undefined" &&
  window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;

const layoutSizeFor = (type: string, size: CupheadSize): CupheadSize => {
  const sizes = widgetSizes(type);
  if (sizes.length === 0) return size;
  if (sizes.some(([w, h]) => w === size.w && h === size.h)) return size;
  const sameHeight = sizes
    .filter(([, h]) => h === size.h)
    .sort(([a], [b]) => a - b);
  const [w, h] = sameHeight[0] ?? sizes[0];
  return { w, h };
};

export const cupheadArt = (art: GameArt, id: string) => art.src(id) ?? "";

function CupheadFit({
  isEditing,
  size,
  children,
}: Readonly<{ isEditing: boolean; size: CupheadSize; children: ReactNode }>) {
  const outerRef = useRef<HTMLDivElement>(null);
  const [seen, setSeen] = useState(false);
  const fit = useFitScale(
    outerRef,
    designSpan(size.w, COLUMN_PX),
    designSpan(size.h, ROW_PX),
    MAX_SCALE
  );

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

  const { handlers, layer } = useGameTip(outerRef, isEditing, CUPHEAD_TIP);

  return (
    <div
      ref={outerRef}
      className={cn("cup-fit", { "cup-fit--editing": isEditing })}
      {...handlers}
    >
      <div
        className={cn("cup-fit__box", {
          "cup-fit__box--measuring": !fit,
          "cup-seen": seen,
        })}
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

interface CupheadWidgetProps extends WidgetProps {
  type: CupheadWidgetType;
  render: (view: CupheadView) => ReactNode;
}

export function CupheadWidget({
  widgetId,
  settings,
  size,
  isEditing,
  type,
  render,
}: Readonly<CupheadWidgetProps>) {
  const { t } = useTranslation("user_profile");
  const { isMe } = useContext(userProfileContext);
  const { section, pending, unsaved } = useCupheadSection(
    widgetId,
    settings,
    type,
    isEditing
  );
  const art = useGameArt(section?.assetsBaseUrl ?? "");
  const text = useCupheadText();

  if (!section) {
    if (pending) return <div className="cup-fit" />;
    return (
      <WidgetEmpty
        label={t(`widget_${type}_name`)}
        text={t(
          unsaved ? "widget_cup_empty_after_save" : "widget_cup_empty_no_stats"
        )}
      />
    );
  }

  if (section.state !== "ok" || !section.data) {
    const slot = section.slot ?? 1;
    let message = t("widget_cup_empty_no_stats");
    if (section.state === "hidden") message = t("widget_cup_empty_hidden");
    else if (isMe) {
      message = t("widget_cup_empty_no_stats_owner", {
        slot: String.fromCodePoint(64 + slot),
      });
    }
    return <WidgetEmpty label={t(`widget_${type}_name`)} text={message} />;
  }

  if (!art) return <div className="cup-fit" />;

  const layoutSize = layoutSizeFor(type, size);
  return (
    <CupheadFit isEditing={isEditing} size={layoutSize}>
      {render({
        data: section.data,
        slot: section.slot ?? 1,
        art,
        text,
        size: layoutSize,
      })}
    </CupheadFit>
  );
}
