import { useEffect, useId, useState } from "react";
import type { IconColors, IconKind } from "./geometry-dash-data";
import { Text } from "./geometry-dash-parts";
import type { GeometryDashView } from "./geometry-dash-widget";

const LAYERS = ["glow", "p2", "p1", "detail"] as const;
const UFO_LAYERS = ["glow", "back", "p2", "p1", "detail"] as const;
const OWNED_GREY = 175;

type Layer = (typeof UFO_LAYERS)[number];
type Rgb = [number, number, number];

export type IconVariant = "player" | "owned" | "locked";

const found = new Set<string>();
const pending = new Map<string, Promise<boolean>>();

function probe(url: string): Promise<boolean> {
  const running = pending.get(url);
  if (running) return running;
  const request = new Promise<boolean>((resolve) => {
    const image = new Image();
    image.onload = () => {
      found.add(url);
      resolve(true);
    };
    image.onerror = () => {
      pending.delete(url);
      resolve(false);
    };
    image.src = url;
  });
  pending.set(url, request);
  return request;
}

const layersOf = (kind: IconKind): readonly Layer[] =>
  kind === "ufo" ? UFO_LAYERS : LAYERS;

function useIconLayers(view: GeometryDashView, kind: IconKind) {
  const sheet = view.art.src("iconkit_ui");
  const urls = sheet
    ? layersOf(kind).map((layer) => ({
        layer,
        url: new URL(
          `../icons/${kind}_${layer}.webp`,
          new URL(sheet, window.location.href)
        ).href,
      }))
    : [];
  const key = urls.map((entry) => entry.url).join(" ");
  const ready = urls.length > 0 && urls.every((entry) => found.has(entry.url));
  const [result, setResult] = useState({ key: "", ok: false });

  useEffect(() => {
    if (!key || ready) return;
    let cancelled = false;
    const settle = (ok: boolean) => {
      if (!cancelled) setResult({ key, ok });
    };
    Promise.all(key.split(" ").map(probe))
      .then((loaded) => settle(loaded.every(Boolean)))
      .catch(() => settle(false));
    return () => {
      cancelled = true;
    };
  }, [key, ready]);

  if (ready) return { state: "ready" as const, urls };
  const failed = result.key === key && !result.ok;
  return { state: failed ? ("missing" as const) : ("loading" as const), urls };
}

const rgbOf = (view: GeometryDashView, index: number): Rgb =>
  view.names.colors[index] ?? [255, 255, 255];

function tintsOf(
  view: GeometryDashView,
  colors: IconColors,
  variant: IconVariant
): Partial<Record<Layer, Rgb>> {
  if (variant === "owned") {
    return { p1: [OWNED_GREY, OWNED_GREY, OWNED_GREY] };
  }
  return {
    p1: rgbOf(view, colors.color1),
    p2: rgbOf(view, colors.color2),
    glow: rgbOf(view, colors.glowColor >= 0 ? colors.glowColor : colors.color2),
  };
}

const matrix = ([r, g, b]: Rgb) =>
  `${r / 255} 0 0 0 0 0 ${g / 255} 0 0 0 0 0 ${b / 255} 0 0 0 0 0 1 0`;

export function Icon({
  view,
  kind,
  id,
  size,
  colors,
  variant,
  label,
}: Readonly<{
  view: GeometryDashView;
  kind: IconKind;
  id: number;
  size: number;
  colors: IconColors;
  variant: IconVariant;
  label?: string;
}>) {
  const prefix = useId().replace(/[^a-zA-Z0-9]/g, "");
  const layers = useIconLayers(view, kind);
  const { columns, kinds } = view.names.icons;
  const total = kinds[kind]?.count ?? columns;
  const index = Math.min(Math.max(id, 1), total) - 1;
  const rows = Math.ceil(total / columns);
  const sprite = {
    width: size,
    height: size,
    backgroundPosition: `${-(index % columns) * size}px ${-Math.floor(index / columns) * size}px`,
    backgroundSize: `${columns * size}px ${rows * size}px`,
  };
  const role = label ? "img" : undefined;

  if (variant === "locked") {
    return (
      <span
        className="gd-sprite"
        role={role}
        aria-label={label}
        style={{
          ...sprite,
          backgroundImage: `url(${view.art.src(`iconkit_sil_${kind}`)})`,
        }}
      />
    );
  }

  if (layers.state !== "ready") {
    return (
      <span
        className={
          layers.state === "missing" ? "gd-icon gd-icon--missing" : "gd-icon"
        }
        role={role}
        aria-label={label}
        style={{ width: size, height: size }}
      >
        {layers.state === "missing" && (
          <Text view={view} px={size * 0.55}>
            ?
          </Text>
        )}
      </span>
    );
  }

  const tints = tintsOf(view, colors, variant);
  const shown = layers.urls.filter(
    ({ layer }) => layer !== "glow" || (variant === "player" && colors.glow)
  );

  return (
    <span
      className="gd-icon"
      role={role}
      aria-label={label}
      style={{ width: size, height: size }}
    >
      {shown.map(({ layer, url }) => {
        const tint = tints[layer];
        const filter = `gd-${layer}-${prefix}`;
        return (
          <span key={layer}>
            {tint && (
              <svg className="gd-defs" aria-hidden="true">
                <filter id={filter} colorInterpolationFilters="sRGB">
                  <feColorMatrix type="matrix" values={matrix(tint)} />
                </filter>
              </svg>
            )}
            <span
              className="gd-sprite"
              style={{
                ...sprite,
                backgroundImage: `url(${JSON.stringify(url)})`,
                filter: tint ? `url(#${filter})` : undefined,
              }}
            />
          </span>
        );
      })}
    </span>
  );
}
