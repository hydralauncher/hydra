import {
  createContext,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ComponentType,
  type CSSProperties,
  type ReactNode,
} from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import { userProfileContext } from "@renderer/context";
import { useGameArt, type GameArt } from "../slot-game/game-art";
import { safeAssetBase } from "../slot-game/asset-base";
import { pickSizeKey } from "../slot-game/size-key";
import { WidgetEmpty } from "../widget-empty";
import type { WidgetProps } from "../widget-props";
import { EmptyCard } from "./bmw-parts";
import { BmwContext, languagePairFile, useBmw, type BmwView } from "./bmw-view";
import { hasTables, useBmwSection, useBmwTables } from "./use-bmw";
import type { BmwTables, BmwWidgetType } from "./bmw-types";
import "../widget-text.scss";
import "../slot-game/stats-widget.scss";
import "./bmw.scss";

const MAX_SCALE = 1.2;
const NARROW_PX = 450;
const TALL_MIN_PX = 250;
const TALL_DESIGN_WIDTH = 400;
const ASPECT_SLACK = 0.25;
const READABLE_SCALE = 0.75;

const FX_SHEETS = [
  "row",
  "cat",
  "tab",
  "box",
  "cna",
  "cnb",
  "cnc",
  "cnr",
  "fl0",
  "fl1",
  "fl2",
  "rgt",
  "rgl",
  "rgn",
  "hb0",
  "hb1",
];

export interface Design {
  w: number;
  h: number;
  tall?: boolean;
}

export interface CardProps<V> {
  data: Record<string, unknown>;
  v: V & Design;
}

export interface EmptyKind {
  icon: string;
  title: string;
  hint: string;
  background: string;
}

interface Spec<V> {
  type: BmwWidgetType;
  variants: Record<string, V & Design>;
  tall?: (height: number) => V & Design;
  empty: EmptyKind;
  isEmpty: (data: Record<string, unknown>, tables: BmwTables) => boolean;
  Card: ComponentType<CardProps<V>>;
}

interface Fitted<V> {
  k: number;
  width: number;
  height: number;
  v: V & Design;
}

function fitDesign<V>(
  spec: Spec<V>,
  key: string,
  box: { w: number; h: number }
): Fitted<V> {
  const scaleOf = (design: Design) =>
    Math.min(box.w / design.w, box.h / design.h, MAX_SCALE);
  const sized = (v: V & Design): Fitted<V> => {
    const k = scaleOf(v);
    return { k, width: Math.ceil(box.w / k), height: Math.ceil(box.h / k), v };
  };
  const declared = spec.variants[key] ?? Object.values(spec.variants)[0];
  const aspect = box.w / box.h;
  const matches =
    Math.abs(Math.log(aspect / (declared.w / declared.h))) < ASPECT_SLACK;
  if (matches) return sized(declared);
  if (spec.tall && box.w < NARROW_PX && box.h > TALL_MIN_PX) {
    return sized(spec.tall(Math.round((box.h / box.w) * TALL_DESIGN_WIDTH)));
  }
  const all = Object.values(spec.variants);
  const readable = all.filter((design) => scaleOf(design) >= READABLE_SCALE);
  const best = readable.length
    ? readable.reduce((a, b) => (b.w * b.h > a.w * a.h ? b : a), readable[0])
    : all.reduce((a, b) => (scaleOf(b) > scaleOf(a) ? b : a), all[0]);
  return sized(best);
}

const PaneContext = createContext<CSSProperties>({});
const BleedContext = createContext({ x: 0, y: 0 });

export const useBleed = () => useContext(BleedContext);

export function Pane({ children }: Readonly<{ children: ReactNode }>) {
  return (
    <div className="bmw-pane" style={useContext(PaneContext)}>
      {children}
    </div>
  );
}

function useView(base: string, art: GameArt, tables: BmwTables): BmwView {
  const { t, i18n } = useTranslation("user_profile");
  const language = i18n.language;
  return useMemo(() => {
    const side = /^(pt|ru|es|zh)/.test(language) ? 1 : 0;
    const format = new Intl.NumberFormat(language);
    const T: BmwView["T"] = (pair) => pair?.[side] || pair?.[0] || "";
    return {
      base: safeAssetBase(base),
      tables,
      has: (name) => art.item(name) !== null,
      url: (name) => art.src(name) ?? "",
      item: (id) =>
        typeof id === "number" ? tables.items[String(id)] : undefined,
      T,
      w: (key) => T(tables.w[key]),
      cw: (key) => T(tables.tx?.w?.[key]),
      t,
      language,
      nf: (value) => format.format(Number(value) || 0),
    };
  }, [base, art, tables, t, language]);
}

function CardRoot<V>({
  spec,
  data,
  fitted,
  isEditing,
}: Readonly<{
  spec: Spec<V>;
  data: Record<string, unknown>;
  fitted: Fitted<V>;
  isEditing: boolean;
}>) {
  const view = useBmw();
  const ref = useRef<HTMLElement>(null);
  const [live, setLive] = useState(false);
  const [off, setOff] = useState(false);
  const { v, width, height, k } = fitted;
  const card = spec.type.slice(spec.type.lastIndexOf("_") + 1);

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const observer = new IntersectionObserver((entries) =>
      entries.forEach((entry) => setOff(!entry.isIntersecting))
    );
    observer.observe(el);
    const listeners = new AbortController();
    const { signal } = listeners;
    el.addEventListener("pointerdown", () => setLive(true), { signal });
    el.addEventListener("keydown", () => setLive(true), { signal });
    el.addEventListener("pointerleave", () => setLive(false), { signal });
    return () => {
      observer.disconnect();
      listeners.abort();
    };
  }, []);

  const vars = useMemo(() => {
    const sheets: Record<string, string> = {};
    for (const sheet of FX_SHEETS) {
      if (view.has(`fx_${sheet}`)) {
        const url = view.url(`fx_${sheet}`);
        sheets[`--fx-${sheet}`] = `url("${url}")`;
      }
    }
    if (view.has("cursor")) {
      sheets["--bmw-cursor"] = `url("${view.url("cursor")}")`;
    }
    return sheets as CSSProperties;
  }, [view]);

  const bleed = useMemo(
    () => ({ x: (width - v.w) / 2, y: (height - v.h) / 2 }),
    [v.w, v.h, width, height]
  );
  const pane = useMemo<CSSProperties>(
    () => ({
      width: v.w,
      height: v.h,
      translate: `${bleed.x}px ${bleed.y}px`,
    }),
    [v.w, v.h, bleed]
  );

  const empty = spec.isEmpty(data, view.tables);
  return (
    <section
      ref={ref}
      className={cn("bmw-wk", `bmw-k-${card}`, { live, "is-off": off })}
      aria-label={view.t(`widget_${spec.type}_name`)}
      lang={view.language}
      inert={isEditing}
      style={{ ...vars, width, height, transform: `scale(${k})` }}
    >
      <PaneContext.Provider value={pane}>
        <BleedContext.Provider value={bleed}>
          {empty ? (
            <EmptyCard
              icon={spec.empty.icon}
              title={view.t(spec.empty.title)}
              hint={view.t(spec.empty.hint)}
              background={spec.empty.background}
              width={width}
              height={height}
            />
          ) : (
            <spec.Card key={`${v.w}x${v.h}`} data={data} v={v} />
          )}
        </BleedContext.Provider>
      </PaneContext.Provider>
    </section>
  );
}

function BmwCard<V>({
  spec,
  assetsBaseUrl,
  data,
  size,
  isEditing,
}: Readonly<{
  spec: Spec<V>;
  assetsBaseUrl: string;
  data: Record<string, unknown>;
  size: WidgetProps["size"];
  isEditing: boolean;
}>) {
  const { t, i18n } = useTranslation("user_profile");
  const art = useGameArt(assetsBaseUrl);
  const tables = useBmwTables(
    assetsBaseUrl,
    languagePairFile("text", i18n.language)
  );
  const [outer, setOuter] = useState<HTMLDivElement | null>(null);
  const [box, setBox] = useState<{ w: number; h: number } | null>(null);

  useLayoutEffect(() => {
    if (!outer) return;
    const measure = () => {
      const { clientWidth: w, clientHeight: h } = outer;
      if (!w || !h) return;
      setBox((now) => (now?.w === w && now.h === h ? now : { w, h }));
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(outer);
    return () => observer.disconnect();
  }, [outer]);

  const view = useView(assetsBaseUrl, art as GameArt, tables as BmwTables);
  const ready = art && tables;
  if (ready && !hasTables(tables)) {
    return (
      <WidgetEmpty
        label={t(`widget_${spec.type}_name`)}
        text={t("widget_black_myth_wukong_empty_not_loaded")}
      />
    );
  }
  const key = pickSizeKey(
    spec.type,
    size,
    Object.keys(spec.variants),
    (value): value is string => value in spec.variants
  );

  return (
    <div ref={setOuter} className="stats-fit">
      {ready && box && (
        <BmwContext.Provider value={view}>
          <CardRoot
            spec={spec}
            data={data}
            fitted={fitDesign(spec, key, box)}
            isEditing={isEditing}
          />
        </BmwContext.Provider>
      )}
    </div>
  );
}

export function createBmwWidget<V>(spec: Spec<V>) {
  return function BmwWidget({
    widgetId,
    settings,
    size,
    isEditing,
  }: Readonly<WidgetProps>) {
    const { isMe } = useContext(userProfileContext);
    const { t } = useTranslation("user_profile");
    const { section, pending, unsaved } = useBmwSection(
      widgetId,
      settings,
      spec.type,
      isEditing
    );
    const label = t(`widget_${spec.type}_name`);
    const prefix = "widget_black_myth_wukong_empty";

    if (!section) {
      if (pending) return <div className="stats-fit" />;
      return (
        <WidgetEmpty
          label={label}
          text={t(unsaved ? `${prefix}_after_save` : `${prefix}_no_stats`)}
        />
      );
    }
    const { data, state } = section;
    if (state !== "ok" || !data) {
      let message = t(`${prefix}_no_stats`);
      if (state === "hidden") message = t(`${prefix}_hidden`);
      else if (isMe) {
        message = t(`${prefix}_no_stats_owner`, { slot: section.slot ?? 1 });
      }
      return <WidgetEmpty label={label} text={message} />;
    }
    return (
      <BmwCard
        key={section.slot}
        spec={spec}
        assetsBaseUrl={section.assetsBaseUrl}
        data={data}
        size={size}
        isEditing={isEditing}
      />
    );
  };
}
