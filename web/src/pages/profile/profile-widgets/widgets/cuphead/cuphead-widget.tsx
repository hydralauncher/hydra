import {
  createContext,
  useContext,
  useEffect,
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
import type { WidgetSettings } from "../../layout/layout-document";
import type { WidgetProps } from "../widget-props";
import { useGameArt, type GameArt } from "../slot-game/game-art";
import { useGameTip } from "../slot-game/game-tip-layer";
import { useCupheadText, type CupheadText } from "./cuphead-text";
import type { CupheadWidgetType } from "./cuphead-types";
import { useCupheadSection } from "./use-cuphead";
import { useCardFit } from "./use-card-fit";
import "../widget-text.scss";
import "./cuphead.scss";

const MAX_SCALE = 1.2;
const SEEN_THRESHOLD = 0.35;
const CUPHEAD_TIP = { host: "cup-tw", tip: "cup-tp", layer: "cup-tip-layer" };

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
  settings: WidgetSettings;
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
  backdrop,
  children,
}: Readonly<{ isEditing: boolean; backdrop: string; children: ReactNode }>) {
  const outerRef = useRef<HTMLDivElement>(null);
  const cardRef = useRef<HTMLDivElement>(null);
  const [seen, setSeen] = useState(false);
  const fit = useCardFit(outerRef, cardRef, MAX_SCALE);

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
      style={
        backdrop
          ? ({ "--cup-backdrop": `url("${backdrop}")` } as CSSProperties)
          : undefined
      }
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
        <SeenContext.Provider value={seen}>
          <div ref={cardRef} className="cup-fit__card">
            {children}
          </div>
        </SeenContext.Provider>
      </div>
      {layer}
    </div>
  );
}

interface CupheadWidgetProps extends WidgetProps {
  type: CupheadWidgetType;
  backdrop: (view: CupheadView) => string;
  render: (view: CupheadView) => ReactNode;
}

export function CupheadWidget({
  widgetId,
  settings,
  size,
  isEditing,
  type,
  backdrop,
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

  const view: CupheadView = {
    data: section.data,
    slot: section.slot ?? 1,
    art,
    text,
    settings,
    size: layoutSizeFor(type, size),
  };
  return (
    <CupheadFit
      isEditing={isEditing}
      backdrop={cupheadArt(art, backdrop(view))}
    >
      {render(view)}
    </CupheadFit>
  );
}
