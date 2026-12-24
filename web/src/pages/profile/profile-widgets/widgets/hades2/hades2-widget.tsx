import {
  createElement,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type HTMLAttributes,
  type ReactNode,
} from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import { userProfileContext } from "@renderer/context";
import { useReducedMotion } from "@renderer/hooks/use-reduced-motion";
import { WidgetEmpty } from "../widget-empty";
import type { WidgetProps } from "../widget-props";
import { useGameArt, type GameArt } from "../slot-game/game-art";
import { useGameTip } from "../slot-game/game-tip-layer";
import { pickSizeKey } from "../slot-game/size-key";
import { useFitScale } from "../slot-game/use-fit-scale";
import { useNarrow } from "../../canvas/use-narrow";
import {
  MAX_FIT_SCALE,
  NAT,
  TIP_DEFAULT_COLOR,
  type Hades2SizeKey,
} from "./hades2-constants";
import { buildHades2Data } from "./hades2-data";
import { Hx2Img, LOOP_VIDEO_CLASS } from "./hades2-media";
import { Hx2VisibleContext } from "./hades2-sprite";
import { useHades2Text, type Hades2Text } from "./hades2-text";
import type { Hades2Data, Hades2WidgetType } from "./hades2-types";
import { useHades2Section } from "./use-hades2";
import "../widget-text.scss";
import "./hades2.scss";

const SEEN_THRESHOLD = 0.2;
const MAX_STRETCH_NARROW = 1.15;
const MAX_STRETCH_WIDE = 1.3;
const STRETCHED_ART = new Set<Hades2WidgetType>(["g_hades2_records"]);
const FRAMED_ART = new Set<Hades2WidgetType>([
  "g_hades2_save_slot",
  "g_hades2_last_night",
  "g_hades2_keepsakes",
  "g_hades2_familiars",
  "g_hades2_fav_familiar",
  "g_hades2_gathering",
]);
const SCENE_ART = "bg/talent.jpg";
const MAX_STAGGER = 24;
const HX_TIP = { host: "hx2-tw", tip: "hx2-tp", layer: "hx2-tip-layer" };

const SIZES: Record<Hades2WidgetType, readonly Hades2SizeKey[]> = {
  g_hades2_save_slot: ["3x1", "1x3", "2x1"],
  g_hades2_arcana: ["2x3", "4x3"],
  g_hades2_grasp: ["1x3"],
  g_hades2_insight: ["1x3", "2x2"],
  g_hades2_last_night: ["2x3", "4x2", "3x2", "1x1"],
  g_hades2_routes: ["2x2", "4x1"],
  g_hades2_fav_weapon: ["2x3", "2x2"],
  g_hades2_keepsakes: ["4x3", "3x3"],
  g_hades2_familiars: ["3x2", "2x1"],
  g_hades2_fav_familiar: ["2x2", "1x1"],
  g_hades2_favorite_god: ["2x2", "4x2"],
  g_hades2_gathering: ["4x1", "2x2"],
  g_hades2_records: ["2x2"],
  g_hades2_rank: ["1x1", "2x1"],
};

const CLASSES: Record<Hades2WidgetType, string> = {
  g_hades2_save_slot: "ss",
  g_hades2_arcana: "ar",
  g_hades2_grasp: "gr",
  g_hades2_insight: "in",
  g_hades2_last_night: "ln",
  g_hades2_routes: "rt",
  g_hades2_fav_weapon: "fw",
  g_hades2_keepsakes: "ks",
  g_hades2_familiars: "fm",
  g_hades2_fav_familiar: "fm fh",
  g_hades2_favorite_god: "fg",
  g_hades2_gathering: "ga",
  g_hades2_records: "rc",
  g_hades2_rank: "rk",
};

const isSizeKey = (key: string): key is Hades2SizeKey => key in NAT;

type TipTag = "button" | "div" | "span";

interface Hx2TipProps extends Omit<HTMLAttributes<HTMLElement>, "children"> {
  as?: TipTag;
  name: string;
  sub?: string;
  body?: string | null;
  color?: string;
  children?: ReactNode;
}

export function Hx2Tip({
  as = "button",
  name,
  sub,
  body,
  color,
  className,
  children,
  ...rest
}: Readonly<Hx2TipProps>) {
  const extra = as === "button" ? { type: "button" } : { tabIndex: 0 };
  return createElement(
    as,
    { ...rest, ...extra, className: cn("hx2-tw", className) },
    children,
    <span className="hx2-tp">
      <b>{name}</b>
      {sub ? <i style={{ color: color ?? TIP_DEFAULT_COLOR }}>{sub}</i> : null}
      {body ? <p>{body}</p> : null}
    </span>
  );
}

export interface Hades2View {
  data: Hades2Data;
  size: Hades2SizeKey;
  width: number;
  height: number;
  art: GameArt;
  text: Hades2Text;
  reduced: boolean;
  src: (...keys: string[]) => string | undefined;
  icon: (key: string) => string | undefined;
  trait: (id: string) => string | undefined;
}

interface Hades2ShellProps {
  isEditing: boolean;
  type: Hades2WidgetType;
  size: Hades2SizeKey;
  label: string;
  lang: string;
  scene?: string;
  children: (width: number, height: number) => ReactNode;
}

function Hades2Shell({
  isEditing,
  type,
  size,
  label,
  lang,
  scene,
  children,
}: Readonly<Hades2ShellProps>) {
  const outerRef = useRef<HTMLDivElement>(null);
  const hxRef = useRef<HTMLElement>(null);
  const [seen, setSeen] = useState(false);
  const [onScreen, setOnScreen] = useState(false);
  const [natW, natH] = NAT[size];
  const fit = useFitScale(outerRef, natW, natH, MAX_FIT_SCALE);

  useEffect(() => {
    const outer = outerRef.current;
    if (!outer) return;
    if (typeof IntersectionObserver === "undefined") {
      setSeen(true);
      setOnScreen(true);
      return;
    }
    const observer = new IntersectionObserver(
      (entries) => {
        const visible = entries.some((entry) => entry.isIntersecting);
        if (visible) setSeen(true);
        setOnScreen(visible);
        outer
          .querySelectorAll<HTMLVideoElement>(`video.${LOOP_VIDEO_CLASS}`)
          .forEach((video) => {
            if (visible) video.play().catch(() => undefined);
            else video.pause();
          });
      },
      { threshold: SEEN_THRESHOLD }
    );
    observer.observe(outer);
    return () => observer.disconnect();
  }, []);

  useLayoutEffect(() => {
    hxRef.current?.querySelectorAll<HTMLElement>(".a").forEach((el, index) => {
      el.style.setProperty("--i", String(Math.min(index, MAX_STAGGER)));
    });
  });

  const { handlers, layer } = useGameTip(outerRef, isEditing, HX_TIP);

  const cardWidth = fit ? fit.w / fit.k : natW;
  const cardHeight = fit ? fit.h / fit.k : natH;
  const stretched = STRETCHED_ART.has(type);
  const maxStretch = useNarrow() ? MAX_STRETCH_NARROW : MAX_STRETCH_WIDE;
  const reach = (natural: number) => natural * maxStretch;
  const framed = FRAMED_ART.has(type);
  let boxWidth = cardWidth;
  let boxHeight = cardHeight;
  if (framed) {
    boxWidth = natW;
    boxHeight = natH;
  } else if (stretched) {
    boxWidth = Math.min(cardWidth, reach((cardHeight * natW) / natH));
    boxHeight = Math.min(cardHeight, reach((cardWidth * natH) / natW));
  }
  const scaled: CSSProperties = fit
    ? {
        width: cardWidth,
        height: cardHeight,
        transform: `scale(${fit.k})`,
      }
    : { width: natW, height: natH, visibility: "hidden" };

  return (
    <div
      ref={outerRef}
      className={cn("hx2-fit", { "hx2-fit--editing": isEditing })}
      onPointerDown={handlers.onPointerDown}
      onPointerOver={handlers.onPointerOver}
      onPointerOut={handlers.onPointerOut}
      onFocus={handlers.onFocus}
      onBlur={handlers.onBlur}
    >
      <section
        ref={hxRef}
        className={cn("hx2", CLASSES[type], { anim: seen })}
        aria-label={label}
        lang={lang}
        style={scaled}
      >
        {framed ? (
          <div className="hx2-scene" aria-hidden="true">
            <Hx2Img className="hx2-scene-art" src={scene} />
            <span className="hx2-motes" />
            <span className="hx2-motes hx2-motes--far" />
          </div>
        ) : null}
        <div
          className={cn("hx2-in", { "hx2-in--boxed": stretched })}
          style={{ width: boxWidth, height: boxHeight }}
        >
          <Hx2VisibleContext.Provider value={onScreen}>
            {children(boxWidth, boxHeight)}
          </Hx2VisibleContext.Provider>
        </div>
      </section>
      {layer}
    </div>
  );
}

interface Hades2WidgetProps extends WidgetProps {
  type: Hades2WidgetType;
  label: (view: Hades2View) => string;
  render: (view: Hades2View) => ReactNode;
}

export function Hades2Widget({
  widgetId,
  settings,
  size,
  isEditing,
  type,
  label,
  render,
}: Readonly<Hades2WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const { isMe } = useContext(userProfileContext);
  const reduced = useReducedMotion();
  const { section, pending, unsaved } = useHades2Section(
    widgetId,
    settings,
    type,
    isEditing
  );
  const art = useGameArt(section?.assetsBaseUrl ?? "");
  const text = useHades2Text(section?.assetsBaseUrl ?? "");
  const raw = section?.data ?? null;
  const data = useMemo(() => (raw ? buildHades2Data(raw) : null), [raw]);

  if (!section) {
    if (pending) return <div className="hx2-fit" />;
    return (
      <WidgetEmpty
        label={t(`widget_${type}_name`)}
        text={t(
          unsaved
            ? "widget_hades2_empty_after_save"
            : "widget_hades2_empty_no_stats"
        )}
      />
    );
  }

  if (section.state !== "ok" || !data) {
    const slot = section.slot ?? 1;
    let message = t("widget_hades2_empty_no_stats");
    if (section.state === "hidden") message = t("widget_hades2_empty_hidden");
    else if (isMe) message = t("widget_hades2_empty_no_stats_owner", { slot });
    return <WidgetEmpty label={t(`widget_${type}_name`)} text={message} />;
  }

  if (!art || !text.ready) return <div className="hx2-fit" />;

  const sizeKey = pickSizeKey(type, size, SIZES[type], isSizeKey);
  const view: Hades2View = {
    data,
    size: sizeKey,
    width: NAT[sizeKey][0],
    height: NAT[sizeKey][1],
    art,
    text,
    reduced,
    src: (...keys) => keys.map((key) => art.src(key)).find(Boolean),
    icon: (key) => art.src(`icon:${key}`),
    trait: (id) => art.src(`trait:${id}`),
  };
  return (
    <Hades2Shell
      isEditing={isEditing}
      type={type}
      size={sizeKey}
      label={label(view)}
      lang={text.lang}
      scene={view.src(SCENE_ART)}
    >
      {(width, height) => render({ ...view, width, height })}
    </Hades2Shell>
  );
}
