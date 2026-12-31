import {
  createContext,
  useContext,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
  type RefObject,
} from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import { userProfileContext } from "@renderer/context";
import { widgetSizes } from "../../layout/layout-rules";
import { WidgetEmpty } from "../widget-empty";
import type { WidgetProps } from "../widget-props";
import { safeAssetBase } from "../slot-game/asset-base";
import { useGameArt, type GameArt } from "../slot-game/game-art";
import { useGameTip } from "../slot-game/game-tip-layer";
import {
  useHollowKnightText,
  type HollowKnightText,
} from "./hollow-knight-text";
import {
  isHollowKnightProfileType,
  type HollowKnightWidgetType,
} from "./hollow-knight-types";
import { useHollowKnightSection } from "./use-hollow-knight";
import "../widget-text.scss";
import "./hollow-knight.scss";

const MAX_SCALE = 1.2;
const SCALE_EPSILON = 0.0005;
const POSITION_EPSILON_PX = 1;
const SEEN_THRESHOLD = 0.35;
const HK_TIP = { host: "hk-tw", tip: "hk-tp", layer: "hk-tip-layer" };

const CSS_ASSETS = [
  "game/anim/menu-pointer-reveal",
  "game/anim/slot-topline-show",
  "game/ui/charm-backboard",
  "game/ui/charm-glow",
  "game/ui/cursor",
  "game/ui/divider-v",
  "game/ui/journal-selector",
  "game/ui/list-arrow",
  "game/ui/new-item-orb",
  "game/ui/next-dot",
  "game/ui/notch-lit",
  "game/ui/notch-over",
  "game/ui/notch-unlit",
  "game/ui/overcharm-backboard",
  "game/anim/ach-fleur",
  "game/anim/menu-fleur",
  "game/ui/ach-backboard",
  "game/ui/divider",
  "game/ui/scroll-fleur",
  "game/ui/scroll-track",
  "ui/charm-select-bl",
  "ui/charm-select-br",
  "ui/charm-select-tl",
  "ui/charm-select-tr",
] as const;

const cssVar = (id: string) => `--hk-${id.replaceAll(/[/_.]/g, "-")}`;

const cssAssets = (art: GameArt): CSSProperties => {
  const vars: Record<string, string> = {};
  for (const id of CSS_ASSETS) {
    const src = art.src(id);
    if (src) vars[cssVar(id)] = `url(${JSON.stringify(src)})`;
  }
  return vars as CSSProperties;
};

export interface HkSize {
  w: number;
  h: number;
}

export interface HkVariant {
  name: string;
  width: number;
  minWidth?: number;
}

const FULL = 960;

const VARIANTS: Record<HollowKnightWidgetType, Record<string, HkVariant>> = {
  g_hk_slots: {
    "3x3": { name: "full", width: 800 },
    "3x2": { name: "short", width: 860, minWidth: 780 },
    "3x1": { name: "wide", width: 860 },
    "2x1": { name: "one", width: 568 },
  },
  g_hk_charms: {
    "3x3": { name: "mid", width: FULL },
    "2x2": { name: "build", width: 568 },
    "2x1": { name: "strip", width: 568 },
    "1x1": { name: "mini", width: 276 },
  },
  g_hk_journal: {
    "3x3": { name: "mid", width: FULL },
    "2x2": { name: "entry", width: 568 },
    "1x1": { name: "count", width: 276 },
  },
  g_hk_pantheons: {
    "4x3": { name: "full", width: FULL },
    "3x3": { name: "mid", width: FULL },
    "4x2": { name: "doors", width: 1152 },
    "2x1": { name: "last", width: 568 },
    "1x2": { name: "tall", width: 276 },
    "1x1": { name: "mini", width: 276 },
  },
  g_hk_achievements: {
    "4x3": { name: "full", width: 1152 },
    "4x2": { name: "short", width: 1152 },
    "3x3": { name: "mid", width: 860 },
    "3x2": { name: "midshort", width: 860 },
    "2x3": { name: "tall", width: 568 },
  },
  g_hk_achievement_icons: {
    "4x2": { name: "wall", width: 1152 },
    "2x2": { name: "grid", width: 568 },
    "2x1": { name: "popup", width: 568 },
    "1x1": { name: "count", width: 276 },
  },
  g_hk_map: {
    "3x3": { name: "mid", width: 860 },
    "2x2": { name: "small", width: 568 },
    "1x1": { name: "count", width: 276 },
  },
  g_hk_grubs: {
    "1x1": { name: "count", width: 276 },
  },
};

export interface HkView {
  size: HkSize;
  variant: string;
  slot: number;
  isEditing: boolean;
  data: Record<string, unknown>;
  art: GameArt;
  artBase: string;
  text: HollowKnightText;
}

const SeenContext = createContext(false);

export const useHkSeen = () => useContext(SeenContext);

export const hkArt = (art: GameArt, id: string) => art.src(id) ?? "";

const prefersReducedMotion = () =>
  typeof window !== "undefined" &&
  window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;

const layoutSizeFor = (type: string, size: HkSize): HkSize => {
  const sizes = widgetSizes(type);
  if (sizes.length === 0) return size;
  if (sizes.some(([w, h]) => w === size.w && h === size.h)) return size;
  const sameHeight = sizes
    .filter(([, h]) => h === size.h)
    .sort(([a], [b]) => a - b);
  const [w, h] = sameHeight[0] ?? sizes[0];
  return { w, h };
};

const variantFor = (type: HollowKnightWidgetType, size: HkSize): HkVariant => {
  const table = VARIANTS[type];
  return table[`${size.w}x${size.h}`] ?? Object.values(table)[0];
};

interface Fit {
  width: number;
  k: number;
  x: number;
  y: number;
}

function useScrollUnlock(ref: RefObject<HTMLElement | null>): boolean {
  const [unlocked, setUnlocked] = useState(false);

  useEffect(() => {
    const element = ref.current;
    if (!element) return;
    const onFocus = (event: FocusEvent) => {
      const target = event.target as Element;
      if (target.matches(":focus-visible")) {
        setUnlocked(element.contains(target));
      }
    };
    const onLeave = (event: PointerEvent) => {
      if (event.pointerType === "mouse") setUnlocked(false);
    };
    const onPointerDown = (event: PointerEvent) => {
      setUnlocked(element.contains(event.target as Node));
    };
    document.addEventListener("focusin", onFocus);
    element.addEventListener("pointerleave", onLeave);
    document.addEventListener("pointerdown", onPointerDown, true);
    return () => {
      document.removeEventListener("focusin", onFocus);
      element.removeEventListener("pointerleave", onLeave);
      document.removeEventListener("pointerdown", onPointerDown, true);
    };
  }, [ref]);

  return unlocked;
}

function HkFit({
  isEditing,
  width,
  minWidth = width,
  type,
  style,
  children,
}: Readonly<{
  isEditing: boolean;
  width: number;
  minWidth?: number;
  type: HollowKnightWidgetType;
  style: CSSProperties;
  children: ReactNode;
}>) {
  const outerRef = useRef<HTMLDivElement>(null);
  const cardRef = useRef<HTMLDivElement>(null);
  const [seen, setSeen] = useState(false);
  const [fit, setFit] = useState<Fit | null>(null);

  useLayoutEffect(() => {
    const outer = outerRef.current;
    const card = cardRef.current;
    if (!outer || !card) return;
    const measure = () => {
      const boxW = outer.clientWidth;
      const boxH = outer.clientHeight;
      const h = card.offsetHeight;
      if (!boxW || !boxH || !h) return;
      const fitted = Math.min(width, Math.max(minWidth, (boxW * h) / boxH));
      const k = Math.min(boxW / fitted, boxH / h, MAX_SCALE);
      const next = {
        width: fitted,
        k,
        x: (boxW - fitted * k) / 2,
        y: (boxH - h * k) / 2,
      };
      setFit((current) =>
        current &&
        Math.abs(current.width - next.width) < POSITION_EPSILON_PX &&
        Math.abs(current.k - next.k) < SCALE_EPSILON &&
        Math.abs(current.x - next.x) < POSITION_EPSILON_PX &&
        Math.abs(current.y - next.y) < POSITION_EPSILON_PX
          ? current
          : next
      );
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(outer);
    observer.observe(card);
    return () => observer.disconnect();
  }, [width, minWidth]);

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

  const { handlers, layer } = useGameTip(outerRef, isEditing, HK_TIP);
  const unlocked = useScrollUnlock(outerRef);

  return (
    <div
      ref={outerRef}
      className={cn("hk-fit", {
        "hk-fit--editing": isEditing,
        "hk-fit--scroll": unlocked,
        "hk-fit--pantheons": type === "g_hk_pantheons",
      })}
      style={style}
      {...handlers}
    >
      <div
        ref={cardRef}
        className={cn("hk-fit__card", {
          "hk-fit__card--measuring": !fit,
          "hk-seen": seen,
        })}
        style={{
          width: fit?.width ?? width,
          transform: fit
            ? `translate(${fit.x.toFixed(2)}px, ${fit.y.toFixed(2)}px) scale(${fit.k.toFixed(4)})`
            : undefined,
        }}
      >
        <SeenContext.Provider value={seen}>{children}</SeenContext.Provider>
      </div>
      {layer}
    </div>
  );
}

interface HollowKnightWidgetProps extends WidgetProps {
  type: HollowKnightWidgetType;
  render: (view: HkView) => ReactNode;
}

export function HollowKnightWidget({
  widgetId,
  settings,
  size,
  isEditing,
  type,
  render,
}: Readonly<HollowKnightWidgetProps>) {
  const { t } = useTranslation("user_profile");
  const { isMe } = useContext(userProfileContext);
  const { section, pending, unsaved } = useHollowKnightSection(
    widgetId,
    settings,
    type,
    isEditing
  );
  const art = useGameArt(section?.assetsBaseUrl ?? "");
  const text = useHollowKnightText(section?.assetsBaseUrl ?? "");

  if (!section) {
    if (pending) return <div className="hk-fit" />;
    return (
      <WidgetEmpty
        label={t(`widget_${type}_name`)}
        text={t(
          unsaved ? "widget_hk_empty_after_save" : "widget_hk_empty_no_stats"
        )}
      />
    );
  }

  if (section.state !== "ok" || !section.data) {
    const slot = section.slot ?? 1;
    const profileWide = isHollowKnightProfileType(type);
    let message = profileWide
      ? t("widget_hk_empty_no_achievements")
      : t("widget_hk_empty_no_stats");
    if (section.state === "hidden") message = t("widget_hk_empty_hidden");
    else if (isMe && profileWide) {
      message = t("widget_hk_empty_no_achievements_owner");
    } else if (isMe) {
      message = t("widget_hk_empty_no_stats_owner", { slot });
    }
    return <WidgetEmpty label={t(`widget_${type}_name`)} text={message} />;
  }

  if (!art || !text.ready) return <div className="hk-fit" />;

  const layoutSize = layoutSizeFor(type, size);
  const variant = variantFor(type, layoutSize);
  return (
    <HkFit
      isEditing={isEditing}
      width={variant.width}
      minWidth={variant.minWidth}
      type={type}
      style={cssAssets(art)}
    >
      {render({
        data: section.data,
        slot: section.slot ?? 1,
        isEditing,
        art,
        artBase: safeAssetBase(section.assetsBaseUrl ?? ""),
        text,
        size: layoutSize,
        variant: variant.name,
      })}
    </HkFit>
  );
}
