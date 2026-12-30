import { useEffect, useRef, useState, type CSSProperties } from "react";
import cn from "classnames";
import { list, str, tierOf } from "./cyberpunk-data";
import { Frame, Img, useCell } from "./cyberpunk-parts";
import { cyberpunkWidget, type CyberpunkView } from "./cyberpunk-widget";

const AREAS = [
  { id: "fc", key: "FrontalCortexCW", side: "L", slots: 3 },
  { id: "arms", key: "ArmsCW", side: "L", slots: 1 },
  { id: "skel", key: "MusculoskeletalSystemCW", side: "L", slots: 3 },
  { id: "ns", key: "NervousSystemCW", side: "L", slots: 3 },
  { id: "integ", key: "IntegumentarySystemCW", side: "L", slots: 3 },
  { id: "os", key: "SystemReplacementCW", side: "R", slots: 1 },
  { id: "face", key: "EyesCW", side: "R", slots: 1 },
  { id: "hands", key: "HandsCW", side: "R", slots: 2 },
  { id: "circ", key: "CardiovascularSystemCW", side: "R", slots: 3 },
  { id: "legs", key: "LegsCW", side: "R", slots: 1 },
] as const;

type AreaId = (typeof AREAS)[number]["id"];

const CAMERA: Record<AreaId, [number, number, number, number]> = {
  fc: [183.19, -41.9, 384.37, 0.12],
  face: [205.35, -3.68, 348.24, 0.25],
  os: [65.27, 3.12, 623.8, -0.06],
  ns: [125.06, 140.69, 507.01, -0.21],
  skel: [146.48, 168.79, 481.5, -0.14],
  circ: [135.53, 168.74, 479.41, -0.19],
  legs: [-3.66, 652.33, 770.94, -0.07],
  arms: [0.51, 412.25, 437.79, 0.18],
  hands: [-40.17, 675.87, 234.61, 0.59],
  integ: [144.05, 192.7, 265.75, -0.01],
};
const SOFT: Partial<Record<AreaId, number>> = {
  arms: 0.6,
  hands: 0.6,
  integ: 0.6,
};
const MOVIE_RATIO = 440 / 463;
const BODY_ART = { w: 735, h: 1781 };
const FLY_MS = 760;
const MOVIE_AT = 0.3;

interface Implant {
  name: string;
  tier: number | null;
}

type Loadout = Record<string, Implant[]>;

const prefetched = new Map<string, Promise<boolean>>();

const prefetch = (src: string) => {
  let ready = prefetched.get(src);
  if (!ready) {
    const image = new Image();
    image.src = src;
    ready = image.decode().then(
      () => true,
      () => false
    );
    prefetched.set(src, ready);
  }
  return ready;
};

function Slots({
  view,
  loadout,
  area,
}: Readonly<{
  view: CyberpunkView;
  loadout: Loadout;
  area: (typeof AREAS)[number];
}>) {
  const implants = loadout[area.key] ?? [];
  const count = Math.max(area.slots, implants.length);
  return (
    <>
      {Array.from({ length: count }, (_, index) => {
        const implant = implants[index];
        if (!implant) {
          return (
            <span key={index} className="sl2 em">
              <s />
            </span>
          );
        }
        const icon = view.names.implants[implant.name];
        return (
          <span key={index} className={cn("sl2", { t5: implant.tier === 5 })}>
            <i />
            <s />
            {icon ? (
              <Img view={view} id={icon} alt={implant.name} />
            ) : (
              <span className="cp-slot-code">{implant.name.slice(0, 2)}</span>
            )}
          </span>
        );
      })}
    </>
  );
}

function CyberwareBody({
  view,
  loadout,
}: Readonly<{ view: CyberpunkView; loadout: Loadout }>) {
  const { w, h } = useCell();
  const { t } = view.text;
  const [hovered, setHovered] = useState<AreaId | null>(null);
  const [zoomed, setZoomed] = useState<AreaId | null>(null);
  const [movie, setMovie] = useState<AreaId | null>(null);
  const [transform, setTransform] = useState("");
  const bodyRef = useRef<HTMLDivElement>(null);
  const zoomRef = useRef<HTMLDivElement>(null);
  const tall = h === 3;
  const wide = w === 3;
  const size = tall ? 48 : 40;
  const bodyHeight = tall ? 450 : 312;
  const bodyWidth = Math.round((bodyHeight * 338) / 808);
  const zoomWidth = tall ? 400 : Math.round(view.box.h * MOVIE_RATIO);
  const lit = zoomed ?? hovered;
  const area = AREAS.find((item) => item.id === zoomed);
  const hoveredArea = AREAS.find((item) => item.id === hovered);

  useEffect(() => {
    const body = bodyRef.current;
    const zoom = zoomRef.current;
    if (!zoomed || !body || !zoom) {
      setTransform("");
      return;
    }
    const [x, y, width] = CAMERA[zoomed];
    const unit = body.offsetWidth / BODY_ART.w;
    const scale = zoom.offsetWidth / (width * unit);
    const left = zoom.offsetLeft - body.offsetLeft - x * unit * scale;
    const top = zoom.offsetTop - body.offsetTop - y * unit * scale;
    setTransform(
      `translate(${left.toFixed(2)}px,${top.toFixed(2)}px) scale(${scale.toFixed(4)})`
    );
  }, [zoomed, view.box.w, view.box.h]);

  useEffect(() => {
    if (!zoomed) return;
    const close = (event: KeyboardEvent) => {
      if (event.key === "Escape") setZoomed(null);
    };
    window.addEventListener("keydown", close);
    return () => window.removeEventListener("keydown", close);
  }, [zoomed]);

  useEffect(() => {
    setMovie(null);
    if (!zoomed) return;
    const src = view.art.src(`mv/${zoomed}`);
    if (!src) return;
    let cancelled = false;
    let timer: number | undefined;
    const started = performance.now();
    prefetch(src)
      .then((ok) => {
        if (!ok || cancelled) return;
        timer = window.setTimeout(
          () => setMovie(zoomed),
          Math.max(0, FLY_MS * MOVIE_AT - (performance.now() - started))
        );
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [zoomed, view.art]);

  const nameOf = (id: AreaId) => t(`widget_cyberpunk_area_${id}`);

  const column = (side: "L" | "R") => (
    <div
      className={cn("cp-col", side)}
      style={
        {
          justifyContent: "space-between",
          height: bodyHeight - (tall ? 16 : 4),
          "--s": `${size}px`,
          "--lf": `${tall ? 14 : 12}px`,
        } as CSSProperties
      }
    >
      {AREAS.filter((item) => item.side === side).map((item) => (
        <button
          key={item.id}
          type="button"
          className={cn("ar", { hv: hovered === item.id })}
          aria-label={t("widget_cyberpunk_zoom_in", { area: nameOf(item.id) })}
          onPointerEnter={() => {
            setHovered(item.id);
            const src = view.art.src(`mv/${item.id}`);
            if (src) void prefetch(src);
          }}
          onPointerLeave={() => setHovered(null)}
          onFocus={() => setHovered(item.id)}
          onBlur={() => setHovered(null)}
          onClick={() => setZoomed(item.id)}
        >
          <span className="hd">{nameOf(item.id)}</span>
          <span className="rw">
            <Slots view={view} loadout={loadout} area={item} />
          </span>
        </button>
      ))}
    </div>
  );

  const tooltip = () => {
    if (!hoveredArea || zoomed) return null;
    const implants = loadout[hoveredArea.key] ?? [];
    const first = implants[0];
    const left = hoveredArea.side === "L";
    const offset = view.box.w / 2 + bodyWidth / 2 + (wide ? 24 : 4);
    return (
      <div
        className="tt"
        style={{
          display: "block",
          width: wide ? undefined : 192,
          [left ? "left" : "right"]: offset,
          top: tall ? 90 : 36,
        }}
      >
        <u>{t("widget_cyberpunk_equipped")}</u>
        <div>
          <b>{first?.name ?? nameOf(hoveredArea.id)}</b>
          {first?.tier ? (
            <em className={cn({ t5: first.tier === 5 })}>
              {t("widget_cyberpunk_tier", { tier: first.tier })}
            </em>
          ) : null}
          <p>
            {t("widget_cyberpunk_implants", {
              count: implants.length,
              area: nameOf(hoveredArea.id),
            })}
          </p>
        </div>
      </div>
    );
  };

  const movieSrc = movie ? view.art.src(`mv/${movie}`) : undefined;
  const soft = movie ? SOFT[movie] : undefined;
  return (
    <Frame
      view={view}
      kind="v2 c2"
      className={cn({ there: movie !== null })}
      zoom={zoomed ?? undefined}
      side={zoomed ? undefined : hoveredArea?.side}
      style={soft ? ({ "--u": soft } as CSSProperties) : undefined}
    >
      <div className="cp-c2-zoomable">
        <div className="mn">
          <div
            className="abs cp-c2-stage"
            style={{ gap: wide ? 26 : tall ? 8 : 14 }}
          >
            {column("L")}
            <div
              ref={bodyRef}
              className="bd2"
              style={{ width: bodyWidth, height: bodyHeight, transform }}
            >
              <div className="bm">
                <Img
                  view={view}
                  id="cw2/b_idle"
                  style={{ opacity: 1 }}
                  alt={t("widget_cyberpunk_body_scan")}
                />
                {AREAS.map((item) => (
                  <Img
                    key={item.id}
                    view={view}
                    id={`cw2/b_${item.id}`}
                    style={{
                      opacity: lit === item.id && movie !== item.id ? 1 : 0,
                    }}
                  />
                ))}
              </div>
              {movie && movieSrc && (
                <img
                  className="ov in"
                  src={movieSrc}
                  alt=""
                  style={{
                    left: `${CAMERA[movie][0] / 7.35}%`,
                    top: `${CAMERA[movie][1] / 17.81}%`,
                    width: `${CAMERA[movie][2] / 7.35}%`,
                    height: `${CAMERA[movie][2] / MOVIE_RATIO / 17.81}%`,
                    transform: `rotate(${CAMERA[movie][3]}deg)`,
                  }}
                />
              )}
            </div>
            {column("R")}
          </div>
          {tooltip()}
        </div>
        <div className="zm">
          <div
            ref={zoomRef}
            className="zi"
            style={{
              position: "absolute",
              right: wide ? 70 : 0,
              bottom: 0,
              width: zoomWidth,
              height: zoomWidth / MOVIE_RATIO,
            }}
          />
          <div
            className="abs"
            style={
              {
                left: wide ? 64 : 26,
                top: tall ? 26 : 22,
                width: wide ? 290 : tall ? 230 : 206,
                "--s": `${tall ? 56 : 44}px`,
              } as CSSProperties
            }
          >
            {area && (
              <>
                <div className="nv">
                  <span className="zn">{nameOf(area.id)}</span>
                </div>
                <div className="zs cp-zoom-slots">
                  <Slots view={view} loadout={loadout} area={area} />
                </div>
                <div className="rl" />
                <div className="zl cp-zoom-list">
                  {(loadout[area.key] ?? []).map((implant, index) => (
                    <div key={index}>
                      <b className="cn u">{implant.name}</b>{" "}
                      {implant.tier && (
                        <span
                          style={{
                            color: implant.tier === 5 ? "#ff9a3d" : "#a24bff",
                          }}
                        >
                          {t("widget_cyberpunk_tier", { tier: implant.tier })}
                        </span>
                      )}
                    </div>
                  ))}
                </div>
              </>
            )}
          </div>
          <button
            type="button"
            className="abs cp-zoom-back"
            tabIndex={zoomed ? 0 : -1}
            style={{ left: wide ? 64 : 26, bottom: 26 }}
            onClick={() => setZoomed(null)}
          >
            <span className="kb">ESC</span> {t("widget_cyberpunk_full_body")}
          </button>
        </div>
      </div>
    </Frame>
  );
}

export const CyberpunkCyberwareWidget = cyberpunkWidget<Loadout>({
  type: "g_cyberpunk_cyberware",
  minWidth: (size) => (size.h === 3 ? 600 : 520),
  hasControls: true,
  read: (data) => {
    const loadout: Loadout = {};
    for (const area of list(data.areas)) {
      const key = str(area.area);
      if (!key) continue;
      loadout[key] = list(area.items).flatMap((item) => {
        const name = str(item.name);
        return name ? [{ name, tier: tierOf(str(item.quality)) }] : [];
      });
    }
    return Object.values(loadout).some((items) => items.length > 0)
      ? loadout
      : null;
  },
  summary: (loadout, { t }) =>
    t("widget_cyberpunk_cyberware_summary", {
      list: Object.values(loadout)
        .flat()
        .map((implant) => implant.name)
        .join(", "),
    }),
  render: (loadout, view) => <CyberwareBody view={view} loadout={loadout} />,
});
