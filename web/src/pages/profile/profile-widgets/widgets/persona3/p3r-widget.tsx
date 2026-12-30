import { useContext, useMemo, type CSSProperties, type ReactNode } from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import { userProfileContext } from "@renderer/context";
import { widgetSizes } from "../../layout/layout-rules";
import { useGameArt } from "../slot-game/game-art";
import { pickSizeKey } from "../slot-game/size-key";
import { isRecord } from "../slot-game/slot-section";
import { WidgetEmpty } from "../widget-empty";
import type { WidgetProps } from "../widget-props";
import { P3RContext } from "./p3r-kit";
import { P3R_AIGIS, type P3RWidgetType } from "./p3r-types";
import { useP3RText } from "./p3r-text";
import { useP3RSection } from "./use-p3r";
import type { TileSize } from "./p3r-tile";
import "../widget-text.scss";
import "./p3r-design.scss";
import "./p3r.scss";

export interface P3RCardProps {
  data: Record<string, unknown>;
  size: TileSize;
  aigis: boolean;
  widgetId: string;
}

interface P3RWidgetSpec {
  type: P3RWidgetType;
  sizes: readonly `${number}x${number}`[];
  Card: (props: Readonly<P3RCardProps>) => ReactNode;
}

const FILTERS: readonly (readonly [string, string])[] = [
  ["cy6", "0 0 0 0 .42 0 0 0 0 .95 0 0 0 0 1 0 0 0 1 0"],
  ["kBl", "0 0 0 0 .08 0 0 0 0 .08 0 0 0 0 .95 0 0 0 1 0"],
  ["kHi", "0 0 0 0 .42 0 0 0 0 1 0 0 0 0 1 0 0 0 1 0"],
  ["kLo", "0 0 0 0 .031 0 0 0 0 .784 0 0 0 0 1 0 0 0 1 0"],
  ["kNv", "0 0 0 0 .063 0 0 0 0 .086 0 0 0 0 .314 0 0 0 1 0"],
  ["kNt", "0 0 0 0 .027 0 0 0 0 .051 0 0 0 0 .235 0 0 0 1 0"],
  ["kDg", "0 0 0 0 .05 0 0 0 0 .42 0 0 0 0 .1 0 0 0 1 0"],
  ["kCy", ".133 0 0 0 0 0 .894 0 0 0 0 0 .894 0 0 0 0 0 1 0"],
  ["kGr", ".275 0 0 0 0 0 .816 0 0 0 0 0 .604 0 0 0 0 0 1 0"],
  ["kYe", "0 0 0 0 .902 0 0 0 0 .902 0 0 0 0 .039 0 0 0 1 0"],
  ["kLm", "0 0 0 0 .949 0 0 0 0 .949 0 0 0 0 .769 0 0 0 1 0"],
];

function Filters() {
  return (
    <svg className="p3r-filters" aria-hidden="true">
      {FILTERS.map(([id, values]) => (
        <filter
          key={id}
          id={`p3r-${id}`}
          colorInterpolationFilters="sRGB"
          x="0"
          y="0"
          width="100%"
          height="100%"
        >
          <feColorMatrix values={values} />
        </filter>
      ))}
    </svg>
  );
}

const ART_VARIABLES = [
  ["--sp1", "sp1"],
  ["--sp2", "sp2"],
  ["--cau", "cau"],
  ["--wat", "wat"],
  ["--bg8", "bg8"],
  ["--bg8x", "bg8x"],
  ["--tsky", "tsky"],
] as const;

function Art({
  spec,
  assetsBaseUrl,
  card,
}: Readonly<{
  spec: P3RWidgetSpec;
  assetsBaseUrl: string;
  card: P3RCardProps;
}>) {
  const { t, i18n } = useTranslation("user_profile");
  const art = useGameArt(assetsBaseUrl);
  const text = useP3RText(assetsBaseUrl);
  const language = i18n.language;
  const view = useMemo(
    () =>
      art && text
        ? {
            art,
            text,
            t,
            locale: language,
            pt: language.startsWith("pt"),
          }
        : null,
    [art, text, t, language]
  );
  if (!view) return <div className="p3r" />;
  if (!view.art.item("a58") || view.text.arcana.length === 0) {
    return (
      <WidgetEmpty
        label={t(`widget_${spec.type}_name`)}
        text={t("widget_p3r_empty_not_loaded")}
      />
    );
  }
  return <Body spec={spec} view={view} card={card} />;
}

function Body({
  spec,
  view,
  card,
}: Readonly<{
  spec: P3RWidgetSpec;
  view: Omit<NonNullable<React.ContextType<typeof P3RContext>>, "isEditing">;
  card: P3RCardProps & { isEditing?: boolean };
}>) {
  const { isEditing = false, ...props } = card;
  const variables = Object.fromEntries(
    ART_VARIABLES.map(([name, id]) => [
      name,
      `url(${JSON.stringify(view.art.src(id) ?? "")})`,
    ])
  ) as CSSProperties;
  return (
    <P3RContext.Provider value={{ ...view, isEditing }}>
      <div
        className={cn("p3r", `p3r--${spec.type.slice("g_p3r_".length)}`)}
        style={variables}
      >
        <Filters />
        <spec.Card {...props} />
      </div>
    </P3RContext.Provider>
  );
}

export function p3rWidget(spec: P3RWidgetSpec) {
  const fallback = spec.sizes[0];
  return function P3RWidget({
    widgetId,
    settings,
    size,
    isEditing,
  }: Readonly<WidgetProps>) {
    const { isMe } = useContext(userProfileContext);
    const { t } = useTranslation("user_profile");
    const { section, pending, unsaved } = useP3RSection(
      widgetId,
      settings,
      spec.type,
      isEditing
    );
    const label = t(`widget_${spec.type}_name`);

    if (!section) {
      if (pending) return <div className="p3r" />;
      return (
        <WidgetEmpty
          label={label}
          text={t(
            unsaved
              ? "widget_p3r_empty_after_save"
              : "widget_p3r_empty_no_stats"
          )}
        />
      );
    }

    const { data, state } = section;
    if (state !== "ok" || !isRecord(data)) {
      let message = t("widget_p3r_empty_no_stats");
      if (state === "hidden") message = t("widget_p3r_empty_hidden");
      else if (isMe) message = t("widget_p3r_empty_no_stats_owner");
      return <WidgetEmpty label={label} text={message} />;
    }

    const ruled = widgetSizes(spec.type)[0]?.join("x") ?? fallback;
    const key = pickSizeKey(
      spec.type,
      size,
      spec.sizes,
      (value): value is `${number}x${number}` =>
        (spec.sizes as readonly string[]).includes(value)
    );
    const [w, h] = key.split("x").map(Number);
    return (
      <Art
        spec={spec}
        assetsBaseUrl={section.assetsBaseUrl}
        card={
          {
            data,
            widgetId,
            isEditing,
            aigis: data.story === P3R_AIGIS,
            size: { w, h, variant: key !== ruled },
          } as P3RCardProps
        }
      />
    );
  };
}
