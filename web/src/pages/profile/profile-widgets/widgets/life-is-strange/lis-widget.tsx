import {
  createContext,
  useContext,
  useEffect,
  useMemo,
  useRef,
  type CSSProperties,
  type RefObject,
  type ReactNode,
} from "react";
import cn from "classnames";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { userProfileContext } from "@renderer/context";
import { widgetSizes } from "../../layout/layout-rules";
import { useGameArt, type GameArt } from "../slot-game/game-art";
import { useStatsSection } from "../slot-game/stats-section";
import { useFitScale } from "../slot-game/use-fit-scale";
import { pickSizeKey } from "../slot-game/size-key";
import { WidgetEmpty } from "../widget-empty";
import type { WidgetProps } from "../widget-props";
import {
  textLanguage,
  useLisData,
  useLisGameText,
  type LisData,
  type LisText,
} from "./lis-game-text";
import { SIZE_KEYS, designHeight, isTall, type SizeKey } from "./lis-geometry";
import type { LisWidgetType } from "./lis-types";
import { useLisFit } from "./use-lis-fit";
import { useLisTip } from "./use-lis-tip";
import "../widget-text.scss";
import "./lis.scss";

const OFFSCREEN_MARGIN = "120px";
const STRETCHED_WIDTH = 360;
const COMPACT_FROM = 10_000;
const SECONDS_PER_MINUTE = 60;
const SECONDS_PER_HOUR = 3600;

const isSizeKey = (key: string): key is SizeKey =>
  (SIZE_KEYS as readonly string[]).includes(key);

type LisWords = (
  key: string,
  options?: Record<string, string | number>
) => string;

const WORD_PREFIX = "widget_lis_";

const gameWords =
  (text: LisText, t: TFunction<"user_profile">): LisWords =>
  (key, options = {}) => {
    const word = text.u?.[key.slice(WORD_PREFIX.length)];
    if (!word) return t(key, options);
    return word.replaceAll(/{{(\w+)}}/g, (_, name) =>
      String(options[name] ?? "")
    );
  };

interface LisWorld {
  art: GameArt;
  data: LisData;
  text: LisText;
  z: SizeKey;
  t: LisWords;
  n: (value: number) => string;
  short: (value: number) => string;
  time: (seconds: number) => string;
}

export interface LisView extends LisWorld {
  w: number;
}

const ViewContext = createContext<LisView | null>(null);

export const useLisView = () => useContext(ViewContext) as LisView;

const CSS_ART = [
  "ad",
  "ar",
  "bf",
  "check",
  "env",
  "frame",
  "leaf",
  "lp",
  "qrew",
  "rtitle",
  "sel1",
  "sel2",
  "sel3",
  "sl1",
  "sl2",
  "sl3",
  "tab",
  "wb",
  "cur_dark1",
  "cur_dark2",
  "cur_dark3",
  "cur_light1",
  "cur_light2",
  "cur_light3",
];

export const artVars = (art: GameArt): CSSProperties =>
  Object.fromEntries(
    CSS_ART.flatMap((id) => {
      const src = art.src(id);
      return src ? [[`--lis-${id}`, `url(${JSON.stringify(src)})`]] : [];
    })
  ) as CSSProperties;

function useRovingFocus(ref: RefObject<HTMLElement | null>) {
  useEffect(() => {
    const root = ref.current;
    root?.addEventListener("keydown", rove);
    return () => root?.removeEventListener("keydown", rove);
  }, [ref]);
}

function usePauseOffscreen(ref: RefObject<HTMLElement | null>) {
  useEffect(() => {
    const card = ref.current;
    if (!card || typeof IntersectionObserver === "undefined") return;
    const observer = new IntersectionObserver(
      ([entry]) => card.toggleAttribute("data-off", !entry.isIntersecting),
      { rootMargin: OFFSCREEN_MARGIN }
    );
    observer.observe(card);
    return () => observer.disconnect();
  }, [ref]);
}

function rove(event: KeyboardEvent) {
  if (!event.key.startsWith("Arrow")) return;
  const active = event.target as HTMLElement;
  const group = active.closest(".lis-rov");
  if (!group) return;
  const items = [...group.querySelectorAll<HTMLElement>("[tabindex]")];
  const from = items.indexOf(active);
  const step = event.key === "ArrowRight" || event.key === "ArrowDown" ? 1 : -1;
  const next = items[from + step];
  if (from < 0 || !next) return;
  event.preventDefault();
  active.tabIndex = -1;
  next.tabIndex = 0;
  next.focus();
}

function LisStage({
  world,
  hasWide,
  label,
  isEditing,
  className,
  children,
}: Readonly<{
  world: LisWorld;
  hasWide: boolean;
  label: string;
  isEditing: boolean;
  className: string;
  children: (view: LisView) => ReactNode;
}>) {
  const outer = useRef<HTMLDivElement>(null);
  const height = designHeight(world.z);
  const fit = useFitScale(outer, 1, height, Infinity);
  const w = fit ? Math.round((fit.w / fit.k) * 100) / 100 : 0;
  const isStretched = world.z === "1x1" && w >= STRETCHED_WIDTH;
  const z = isStretched && hasWide ? "2x1" : world.z;
  const view = useMemo<LisView>(() => ({ ...world, w, z }), [world, w, z]);
  const card = useRef<HTMLDivElement>(null);
  useLisFit(card);
  useRovingFocus(card);
  usePauseOffscreen(card);
  const tipHandlers = useLisTip(card, isEditing);
  const vars = useMemo(() => artVars(world.art), [world.art]);
  const { i18n } = useTranslation();
  const lang = textLanguage(i18n.language);

  return (
    <div ref={outer} className="lis">
      <section
        ref={card}
        aria-label={label}
        inert={isEditing}
        lang={lang}
        className={cn("lis-w", `lis-s${z}`, className, {
          "lis-tall": isTall(z),
          "lis-w--ready": fit,
        })}
        style={{
          ...vars,
          width: w,
          height,
          transform: fit ? `scale(${fit.k})` : undefined,
        }}
        {...tipHandlers}
      >
        {fit && (
          <ViewContext.Provider value={view}>
            {children(view)}
          </ViewContext.Provider>
        )}
      </section>
    </div>
  );
}

interface LisSpec<T> {
  type: LisWidgetType;
  read: (data: Record<string, unknown>) => T | null;
  render: (value: T, view: LisView) => ReactNode;
}

export function lisWidget<T>(spec: LisSpec<T>) {
  const card = spec.type.slice("g_lis_".length);

  function LisCard({
    data,
    base,
    size,
    isEditing,
  }: Readonly<{
    data: Record<string, unknown>;
    base: string;
    size: WidgetProps["size"];
    isEditing: boolean;
  }>) {
    const { t, i18n } = useTranslation("user_profile");
    const art = useGameArt(base);
    const tables = useLisData(base && `${base}/data`);
    const text = useLisGameText(
      base && `${base}/text/${textLanguage(i18n.language)}`
    );
    const hasWide = widgetSizes(spec.type).some(
      ([columns, rows]) => columns === 2 && rows === 1
    );
    const z = pickSizeKey(spec.type, size, SIZE_KEYS, isSizeKey);
    const format = useMemo(
      () => new Intl.NumberFormat(i18n.language),
      [i18n.language]
    );
    const value = useMemo(() => spec.read(data), [data]);
    const label = t(`widget_${spec.type}_name`);

    const world = useMemo<LisWorld | null>(() => {
      if (!art || !tables || !text) return null;
      const words = gameWords(text, t);
      return {
        art,
        data: tables,
        text,
        z,
        t: words,
        n: (amount) => format.format(amount),
        short: (amount) =>
          amount < COMPACT_FROM
            ? format.format(amount)
            : new Intl.NumberFormat(i18n.language, {
                notation: "compact",
                maximumFractionDigits: 0,
              }).format(amount),
        time: (seconds) => {
          const hours = Math.floor(seconds / SECONDS_PER_HOUR);
          const minutes = Math.floor(
            (seconds % SECONDS_PER_HOUR) / SECONDS_PER_MINUTE
          );
          if (hours) {
            return words("widget_lis_time_hours", {
              hours,
              minutes: String(minutes).padStart(2, "0"),
            });
          }
          return words("widget_lis_time_minutes", {
            minutes: minutes || seconds < 1 ? minutes : "<1",
          });
        },
      };
    }, [art, tables, text, z, t, format, i18n.language]);

    if (!world || !tables || !text) return <div className="lis" />;
    if (!tables.scn.length || !text.ept.length) {
      return (
        <WidgetEmpty label={label} text={t("widget_lis_empty_not_loaded")} />
      );
    }
    if (value === null) {
      return <WidgetEmpty label={label} text={t("widget_lis_empty_record")} />;
    }
    return (
      <LisStage
        world={world}
        hasWide={hasWide}
        label={label}
        isEditing={isEditing}
        className={`lis-w-${card}`}
      >
        {(view) => spec.render(value, view)}
      </LisStage>
    );
  }

  return function LisWidget({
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
      if (pending) return <div className="lis" />;
      return (
        <WidgetEmpty
          label={label}
          text={t(
            unsaved
              ? "widget_lis_empty_after_save"
              : "widget_lis_empty_no_stats"
          )}
        />
      );
    }
    const { data, state } = section;
    if (state !== "ok" || !data) {
      let message = t("widget_lis_empty_no_stats");
      if (state === "hidden") message = t("widget_lis_empty_hidden");
      else if (isMe) message = t("widget_lis_empty_no_stats_owner");
      return <WidgetEmpty label={label} text={message} />;
    }
    return (
      <LisCard
        data={data}
        base={section.assetsBaseUrl}
        size={size}
        isEditing={isEditing}
      />
    );
  };
}
