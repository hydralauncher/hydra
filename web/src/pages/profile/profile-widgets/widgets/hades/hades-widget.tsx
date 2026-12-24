import {
  createContext,
  createElement,
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type FocusEvent,
  type HTMLAttributes,
  type PointerEvent,
  type ReactNode,
} from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import { userProfileContext } from "@renderer/context";
import { widgetSizes } from "../../layout/layout-rules";
import { WidgetEmpty } from "../widget-empty";
import type { WidgetProps } from "../widget-props";
import {
  useGameArt,
  type AssetItem,
  type GameArt,
} from "../slot-game/game-art";
import { useGameTip } from "../slot-game/game-tip-layer";
import { useFitScale } from "../slot-game/use-fit-scale";
import { MAX_FIT_SCALE, NAT, RCOL, type HadesSizeKey } from "./hades-constants";
import { buildHadesSample } from "./hades-data";
import { useHadesText, type HadesText } from "./hades-text";
import type { HadesSample, HadesWidgetType } from "./hades-types";
import { HxPlumFrame, HxRunFrame } from "./hx-frames";
import { useHadesSection } from "./use-hades";
import "../widget-text.scss";
import "./hades.scss";

const SEEN_THRESHOLD = 0.2;
const MAX_STAGGER = 24;
const MS_PER_SECOND = 1000;
const DEFAULT_FPS = 30;
const HX_TIP = { host: "hx-tw", tip: "hx-tp", layer: "hx-tip-layer" };
const TIP_FALLBACK_COLOR = "#b39e58";
const TIP_ACTIVE_COLOR = "#f0273a";
const TIP_ALTERNATE_COLOR = "#c7ff1b";

const CSS_ASSETS = {
  runbox: "ui:runbox9",
  plum: "ui:plum9",
  mpanel: "ui:mirrorpanel",
  bar: "ui:bar",
  barGray: "ui:barGray",
  slot: "ui:slot",
  slotHi: "ui:slotHi",
  glow: "glow",
} as const;

const cssAssets = (art: GameArt): CSSProperties => {
  const vars: Record<string, string> = {};
  for (const [name, key] of Object.entries(CSS_ASSETS)) {
    const src = art.src(key);
    if (src) vars[`--${name}`] = `url(${JSON.stringify(src)})`;
  }
  return vars as CSSProperties;
};

const SIZES: Record<HadesWidgetType, readonly HadesSizeKey[]> = {
  g_hades_save_slot: ["3x1", "1x3", "2x1"],
  g_hades_last_escape: ["4x2", "3x2", "1x1"],
  g_hades_deaths: ["3x2", "3x1"],
  g_hades_keepsakes: ["4x3", "3x3"],
  g_hades_mirror: ["2x3"],
  g_hades_bonds: ["4x3"],
  g_hades_arms: ["4x2", "3x2"],
  g_hades_records: ["3x2", "2x2"],
  g_hades_resources: ["4x1", "2x1"],
  g_hades_prophecies: ["2x4", "2x3"],
  g_hades_escapes: ["1x1"],
  g_hades_fishing: ["2x2"],
  g_hades_favorite_god: ["2x2", "4x2"],
  g_hades_god_speaks: ["4x2", "2x2"],
};

type HadesFrame = "run" | "plum-s" | "plum-l" | null;

const PLUM_BORDER = { tiny: 30, small: 40, large: 58 };

export interface HadesBox {
  w: number;
  h: number;
}

type HadesLayer = (box: HadesBox) => ReactNode;

const FRAMES: Record<HadesWidgetType, (size: HadesSizeKey) => HadesFrame> = {
  g_hades_save_slot: () => null,
  g_hades_last_escape: (size) => (size === "1x1" ? "plum-s" : "run"),
  g_hades_deaths: () => null,
  g_hades_keepsakes: () => null,
  g_hades_mirror: () => null,
  g_hades_bonds: () => null,
  g_hades_arms: () => "run",
  g_hades_records: () => "run",
  g_hades_resources: () => "plum-s",
  g_hades_prophecies: () => "plum-l",
  g_hades_escapes: () => "plum-s",
  g_hades_fishing: () => "run",
  g_hades_favorite_god: () => null,
  g_hades_god_speaks: () => null,
};

const CLASSES: Record<HadesWidgetType, (frame: HadesFrame) => string> = {
  g_hades_save_slot: () => "ss",
  g_hades_last_escape: (frame) => `${frame === "run" ? "rl" : "pl"} le-c`,
  g_hades_deaths: () => "de",
  g_hades_keepsakes: () => "ks",
  g_hades_mirror: () => "mi",
  g_hades_bonds: () => "bd",
  g_hades_arms: () => "rl",
  g_hades_records: () => "rl",
  g_hades_resources: () => "rs",
  g_hades_prophecies: () => "pr",
  g_hades_escapes: () => "es",
  g_hades_fishing: () => "rl fic",
  g_hades_favorite_god: () => "fg",
  g_hades_god_speaks: () => "gs",
};

const FLUID_TYPES: ReadonlySet<HadesWidgetType> = new Set([
  "g_hades_save_slot",
  "g_hades_last_escape",
  "g_hades_keepsakes",
  "g_hades_arms",
  "g_hades_records",
  "g_hades_resources",
  "g_hades_prophecies",
  "g_hades_escapes",
  "g_hades_fishing",
  "g_hades_favorite_god",
  "g_hades_god_speaks",
]);

const MAX_FLUID_STRETCH = 1.5;
const MAX_ART_STRETCH = 1.15;

const prefersReducedMotion = () =>
  typeof window !== "undefined" &&
  Boolean(window.matchMedia?.("(prefers-reduced-motion: reduce)").matches);

const isSizeKey = (key: string): key is HadesSizeKey => key in NAT;

const sizeKeyFor = (
  type: HadesWidgetType,
  size: { w: number; h: number }
): HadesSizeKey => {
  const fallback = SIZES[type];
  const ruled = widgetSizes(type)
    .map(([w, h]) => `${w}x${h}`)
    .filter(isSizeKey);
  const keys = ruled.length > 0 ? ruled : fallback;
  const wanted = `${size.w}x${size.h}`;
  const exact = keys.find((key) => key === wanted);
  if (exact) return exact;
  const width = (key: string) => Number(key.split("x")[0]);
  const sameHeight = keys
    .filter((key) => key.endsWith(`x${size.h}`))
    .sort((a, b) => width(a) - width(b));
  return sameHeight[0] ?? keys[0] ?? fallback[0];
};

export const hxToneColor = (tone?: string): string => {
  if (!tone) return TIP_FALLBACK_COLOR;
  if (tone.startsWith("r-")) return RCOL[tone.slice(2)] ?? TIP_FALLBACK_COLOR;
  if (tone === "rA") return TIP_ACTIVE_COLOR;
  if (tone === "rB") return TIP_ALTERNATE_COLOR;
  return TIP_FALLBACK_COLOR;
};

type TipTag = "button" | "div" | "span";

interface HxTipProps extends Omit<HTMLAttributes<HTMLElement>, "children"> {
  as?: TipTag;
  name: string;
  sub?: string;
  body?: string;
  tone?: string;
  children?: ReactNode;
}

export function HxTip({
  as = "button",
  name,
  sub,
  body,
  tone,
  className,
  children,
  ...rest
}: Readonly<HxTipProps>) {
  const extra = as === "button" ? { type: "button" } : { tabIndex: 0 };
  return createElement(
    as,
    { ...rest, ...extra, className: cn("hx-tw", className) },
    children,
    <span className="hx-tp">
      <b>{name}</b>
      {sub ? <i style={{ color: hxToneColor(tone) }}>{sub}</i> : null}
      {body ? <p>{body}</p> : null}
    </span>
  );
}

export type HxSpriteMode = "loop" | "once" | "hover" | "still";

export interface HxAnimItem extends AssetItem {
  cols?: number;
  frameH?: number;
}

export const hxFrameSize = (
  item: AssetItem | null
): { w: number; h: number } | null => {
  const anim = item as HxAnimItem | null;
  return anim?.frameW && anim.frameH
    ? { w: anim.frameW, h: anim.frameH }
    : null;
};

interface SpriteConfig {
  frames: number;
  cols: number;
  fps: number;
  w: number;
  h: number;
  mode: HxSpriteMode;
  frame: number;
}

interface SpriteState extends SpriteConfig {
  t0: number;
  last: number;
  on: boolean;
}

interface HxContextValue {
  art: GameArt;
  register: (el: HTMLElement, config: SpriteConfig) => () => void;
}

const HxContext = createContext<HxContextValue | null>(null);

export const useHx = () => useContext(HxContext);

const setFrame = (el: HTMLElement, state: SpriteConfig, index: number) => {
  const clamped = Math.max(0, Math.min(state.frames - 1, index));
  const position = `${-(clamped % state.cols) * state.w}px ${-Math.floor(clamped / state.cols) * state.h}px`;
  el.style.backgroundPosition = position;
  el.style.setProperty("-webkit-mask-position", position);
  el.style.maskPosition = position;
};

interface HxSpriteProps {
  name: string;
  w: number;
  h: number;
  mode?: HxSpriteMode;
  frame?: number;
  tint?: string;
  className?: string;
  style?: CSSProperties;
}

export function HxSprite({
  name,
  w,
  h,
  mode = "loop",
  frame = 0,
  tint,
  className,
  style,
}: Readonly<HxSpriteProps>) {
  const hx = useContext(HxContext);
  const ref = useRef<HTMLSpanElement>(null);
  const item = hx?.art.item(`anim:${name}`) as HxAnimItem | null | undefined;
  const src = hx?.art.src(`anim:${name}`);
  const frames = item?.frames ?? 1;
  const cols = item?.cols ?? 1;
  const fps = item?.fps ?? DEFAULT_FPS;
  const register = hx?.register;

  useEffect(() => {
    const el = ref.current;
    if (!el || !register || !src) return;
    return register(el, { frames, cols, fps, w, h, mode, frame });
  }, [register, src, frames, cols, fps, w, h, mode, frame]);

  if (!item || !src) return null;
  const rows = Math.ceil(frames / cols);
  const image = `url(${JSON.stringify(src)})`;
  const sheet = {
    "--sw": `${cols * w}px`,
    "--sh": `${rows * h}px`,
  } as CSSProperties;
  const paint: CSSProperties = tint
    ? {
        backgroundColor: tint,
        WebkitMaskImage: image,
        maskImage: image,
        WebkitMaskSize: "var(--sw) var(--sh)",
        maskSize: "var(--sw) var(--sh)",
      }
    : { backgroundImage: image, backgroundSize: "var(--sw) var(--sh)" };
  return (
    <span
      ref={ref}
      className={cn("spr", className)}
      data-mode={mode}
      style={{ width: w, height: h, ...sheet, ...paint, ...style }}
    />
  );
}

export interface HadesView {
  sample: HadesSample;
  size: HadesSizeKey;
  slot: number;
  art: GameArt;
  text: HadesText;
  box: HadesBox;
  I: (key: string) => string | undefined;
  U: (key: string) => string | undefined;
  anim: (key: string) => AssetItem | null;
}

interface HadesShellProps {
  isEditing: boolean;
  type: HadesWidgetType;
  size: HadesSizeKey;
  art: GameArt;
  label: string;
  lang: string;
  backdrop: HadesLayer;
  children: HadesLayer;
}

function HadesShell({
  isEditing,
  type,
  size,
  art,
  label,
  lang,
  backdrop,
  children,
}: Readonly<HadesShellProps>) {
  const outerRef = useRef<HTMLDivElement>(null);
  const hxRef = useRef<HTMLElement>(null);
  const sprites = useRef(new Map<HTMLElement, SpriteState>());
  const [seen, setSeen] = useState(false);
  const started = useRef(false);
  const onScreen = useRef(false);
  const rafId = useRef(0);
  const [natW, natH] = NAT[size];
  const fit = useFitScale(outerRef, natW, natH, MAX_FIT_SCALE);
  const frame = FRAMES[type](size);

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
          setSeen(true);
        }
      },
      { threshold: SEEN_THRESHOLD }
    );
    observer.observe(outer);
    return () => observer.disconnect();
  }, [seen]);

  const stop = useCallback(() => {
    cancelAnimationFrame(rafId.current);
    rafId.current = 0;
  }, []);

  const wake = useCallback(() => {
    if (rafId.current || !started.current || !onScreen.current) return;
    const tick = (now: number) => {
      let moving = false;
      for (const [el, state] of sprites.current) {
        if (state.mode === "still") continue;
        if (state.mode === "hover" && !state.on) continue;
        const raw = Math.floor(((now - state.t0) / MS_PER_SECOND) * state.fps);
        const index =
          state.mode === "once"
            ? Math.min(raw, state.frames - 1)
            : raw % state.frames;
        if (index !== state.last) {
          state.last = index;
          setFrame(el, state, index);
        }
        const done = state.mode === "once" && index === state.frames - 1;
        if (state.frames > 1 && !done) moving = true;
      }
      rafId.current = moving ? requestAnimationFrame(tick) : 0;
    };
    rafId.current = requestAnimationFrame(tick);
  }, []);

  useEffect(() => {
    const outer = outerRef.current;
    if (!outer) return;
    if (typeof IntersectionObserver === "undefined") {
      onScreen.current = true;
      wake();
      return stop;
    }
    const observer = new IntersectionObserver((entries) => {
      onScreen.current = entries[entries.length - 1].isIntersecting;
      if (onScreen.current) wake();
      else stop();
    });
    observer.observe(outer);
    return () => {
      observer.disconnect();
      onScreen.current = false;
      stop();
    };
  }, [wake, stop]);

  useLayoutEffect(() => {
    hxRef.current?.querySelectorAll<HTMLElement>(".a").forEach((el, index) => {
      el.style.setProperty("--i", String(Math.min(index, MAX_STAGGER)));
    });
  });

  const register = useCallback(
    (el: HTMLElement, config: SpriteConfig) => {
      const state: SpriteState = {
        ...config,
        t0: performance.now(),
        last: -1,
        on: false,
      };
      sprites.current.set(el, state);
      if (config.mode === "still") setFrame(el, config, config.frame);
      else if (prefersReducedMotion()) {
        let index = 0;
        if (config.mode === "once") index = config.frames - 1;
        else if (config.mode === "hover") index = Math.floor(config.frames / 4);
        setFrame(el, config, index);
      } else {
        setFrame(el, config, 0);
        wake();
      }
      return () => {
        sprites.current.delete(el);
      };
    },
    [wake]
  );

  useEffect(() => {
    if (!seen || prefersReducedMotion()) return;
    const start = performance.now();
    for (const state of sprites.current.values()) {
      if (state.mode !== "hover") state.t0 = start;
    }
    started.current = true;
    wake();
  }, [seen, wake]);

  const hoverHost = (target: EventTarget | null) =>
    target instanceof Element ? target.closest<HTMLElement>("[data-hi]") : null;

  const hoverOn = (target: EventTarget | null) => {
    const host = hoverHost(target);
    if (!host) return;
    for (const [el, state] of sprites.current) {
      if (state.mode === "hover" && host.contains(el) && !state.on) {
        state.on = true;
        state.t0 = performance.now();
      }
    }
    wake();
  };

  const hoverOff = (target: EventTarget | null, next: EventTarget | null) => {
    const host = hoverHost(target);
    if (!host || (next instanceof Node && host.contains(next))) return;
    for (const [el, state] of sprites.current) {
      if (state.mode === "hover" && host.contains(el)) {
        state.on = false;
        state.last = -1;
      }
    }
  };

  const { handlers, layer } = useGameTip(outerRef, isEditing, HX_TIP);
  const hx = useMemo(() => ({ art, register }), [art, register]);

  const maxStretch =
    type === "g_hades_keepsakes" ? MAX_ART_STRETCH : MAX_FLUID_STRETCH;
  const stretch = (card: number, natural: number) =>
    Math.min(Math.max(card, natural), natural * maxStretch);
  const box: HadesBox =
    fit && FLUID_TYPES.has(type)
      ? { w: stretch(fit.w / fit.k, natW), h: stretch(fit.h / fit.k, natH) }
      : { w: natW, h: natH };

  const scaled: CSSProperties = fit
    ? {
        width: fit.w / fit.k,
        height: fit.h / fit.k,
        transform: `scale(${fit.k})`,
      }
    : { width: natW, height: natH, visibility: "hidden" };

  return (
    <div
      ref={outerRef}
      className={cn("hx-fit", { "hx-fit--editing": isEditing })}
      style={cssAssets(art)}
      onPointerDown={handlers.onPointerDown}
      onPointerOver={(event: PointerEvent) => {
        handlers.onPointerOver(event);
        hoverOn(event.target);
      }}
      onPointerOut={(event: PointerEvent) => {
        handlers.onPointerOut(event);
        hoverOff(event.target, event.relatedTarget);
      }}
      onFocus={(event: FocusEvent) => {
        handlers.onFocus(event);
        hoverOn(event.target);
      }}
      onBlur={(event: FocusEvent) => {
        handlers.onBlur(event);
        hoverOff(event.target, event.relatedTarget);
      }}
    >
      <section
        ref={hxRef}
        className={cn("hx", CLASSES[type](frame), { anim: seen })}
        aria-label={label}
        lang={lang}
        style={scaled}
      >
        {frame === "run" ? <HxRunFrame /> : null}
        {frame === "plum-s" ? (
          <HxPlumFrame
            border={size === "1x1" ? PLUM_BORDER.tiny : PLUM_BORDER.small}
          />
        ) : null}
        {frame === "plum-l" ? <HxPlumFrame border={PLUM_BORDER.large} /> : null}
        <HxContext.Provider value={hx}>
          {backdrop(box)}
          <div className="hx-in" style={{ width: box.w, height: box.h }}>
            {children(box)}
          </div>
        </HxContext.Provider>
      </section>
      {layer}
    </div>
  );
}

interface HadesWidgetProps extends WidgetProps {
  type: HadesWidgetType;
  label: (view: HadesView) => string;
  render?: (view: HadesView) => ReactNode;
  backdrop?: (view: HadesView) => ReactNode;
}

export function HadesWidget({
  widgetId,
  settings,
  size,
  isEditing,
  type,
  label,
  render,
  backdrop,
}: Readonly<HadesWidgetProps>) {
  const { t } = useTranslation("user_profile");
  const { isMe } = useContext(userProfileContext);
  const { section, pending, unsaved } = useHadesSection(
    widgetId,
    settings,
    type,
    isEditing
  );
  const art = useGameArt(section?.assetsBaseUrl ?? "");
  const text = useHadesText(section?.assetsBaseUrl ?? "");
  const data = section?.data ?? null;
  const sample = useMemo(() => (data ? buildHadesSample(data) : null), [data]);

  if (!section) {
    if (pending) return <div className="hx-fit" />;
    return (
      <WidgetEmpty
        label={t(`widget_${type}_name`)}
        text={t(
          unsaved
            ? "widget_hades_empty_after_save"
            : "widget_hades_empty_no_stats"
        )}
      />
    );
  }

  if (section.state !== "ok" || !sample) {
    const slot = section.slot ?? 1;
    let message = t("widget_hades_empty_no_stats");
    if (section.state === "hidden") message = t("widget_hades_empty_hidden");
    else if (isMe) message = t("widget_hades_empty_no_stats_owner", { slot });
    return <WidgetEmpty label={t(`widget_${type}_name`)} text={message} />;
  }

  if (!art || !text.ready) return <div className="hx-fit" />;

  const sizeKey = sizeKeyFor(type, size);
  const view: HadesView = {
    box: { w: NAT[sizeKey][0], h: NAT[sizeKey][1] },
    sample,
    size: sizeKey,
    slot: section.slot ?? 1,
    art,
    text,
    I: (key) => art.src(key),
    U: (key) => art.src(`ui:${key}`),
    anim: (key) => art.item(`anim:${key}`),
  };
  return (
    <HadesShell
      isEditing={isEditing}
      type={type}
      size={sizeKey}
      art={art}
      label={label(view)}
      lang={text.lang}
      backdrop={(box) => (backdrop ? backdrop({ ...view, box }) : null)}
    >
      {(box) => (render ? render({ ...view, box }) : null)}
    </HadesShell>
  );
}
