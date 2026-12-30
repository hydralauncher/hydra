import { useEffect, useId, useRef, useState, type CSSProperties } from "react";
import cn from "classnames";
import { prefersReducedMotion } from "../../canvas/drop-motion";
import { readRewinds } from "./lis-data";
import { sceneIndex } from "./lis-lookup";
import { lisWidget, type LisView } from "./lis-widget";
import { SceneArt, Selection, Tip, ragged, spoken } from "./lis-parts";

type Rewinds = NonNullable<ReturnType<typeof readRewinds>>;

const LOW = 0.045;
const BACK_MS = 1700;
const FORWARD_MS = 750;
const HOLD_MS = 180;
const END_POINT: [number, number] = [38.3, 35.2];
const BAR_PX = 88;

const MAX_FRAME_MS = 50;
const FIRST_FRAME_MS = 16;
const DASH_GAP_PX = 20;
const VORTEX = { w: 180, h: 166 };
const MASK = { w: 200, h: 190 };
const DOT_PX = 38;

function useWind() {
  const path = useRef<SVGPathElement>(null);
  const [progress, setProgress] = useState(1);
  const [back, setBack] = useState(false);
  const state = useRef({ p: 1, dir: 1, hold: 0, frame: 0, at: 0 });

  useEffect(() => () => cancelAnimationFrame(state.current.frame), []);

  const step = (now: number) => {
    const s = state.current;
    const dt = s.at ? Math.min(MAX_FRAME_MS, now - s.at) : FIRST_FRAME_MS;
    s.at = now;
    const length = s.dir < 0 ? BACK_MS : FORWARD_MS;
    s.p = Math.max(LOW, Math.min(1, s.p + (s.dir * dt) / length));
    setProgress(s.p);
    if (s.dir < 0 && s.p <= LOW) {
      s.hold += dt;
      if (s.hold > HOLD_MS) {
        s.dir = 1;
        setBack(false);
      }
    }
    s.frame = s.dir < 0 || s.p < 1 ? requestAnimationFrame(step) : 0;
  };

  const wind = () => {
    if (prefersReducedMotion()) return;
    const s = state.current;
    s.dir = -1;
    s.hold = 0;
    setBack(true);
    if (!s.frame) {
      s.at = 0;
      s.frame = requestAnimationFrame(step);
    }
  };

  return { path, progress, back, wind };
}

function Vortex({
  view,
  wind,
  style,
}: Readonly<{
  view: LisView;
  wind: ReturnType<typeof useWind>;
  style: CSSProperties;
}>) {
  const mask = useId();
  const points = [...view.data.pts, END_POINT];
  const d = `M${points.map((point) => point.join(" ")).join("L")}`;
  const { path, progress } = wind;
  const length = progress < 1 ? (path.current?.getTotalLength() ?? 0) : 0;
  const tip =
    progress < 1 && path.current
      ? path.current.getPointAtLength(length * progress)
      : { x: points.at(-1)![0], y: points.at(-1)![1] };
  return (
    <svg
      className="lis-vx"
      style={style}
      viewBox={`0 0 ${VORTEX.w} ${VORTEX.h}`}
      aria-hidden="true"
    >
      <mask
        id={mask}
        maskUnits="userSpaceOnUse"
        x="-10"
        y="-10"
        width={MASK.w}
        height={MASK.h}
      >
        <path
          ref={path}
          d={d}
          style={
            progress < 1
              ? {
                  strokeDasharray: `${length * progress} ${length + DASH_GAP_PX}`,
                }
              : undefined
          }
        />
      </mask>
      <image
        href={view.art.src("vortex")}
        width={VORTEX.w}
        height={VORTEX.h}
        mask={`url(#${mask})`}
      />
      <g transform={`translate(${tip.x} ${tip.y})`}>
        <image
          href={view.art.src("dot")}
          x={-DOT_PX / 2}
          y={-DOT_PX / 2}
          width={DOT_PX}
          height={DOT_PX}
        />
      </g>
    </svg>
  );
}

const vortexStyle = (width: number, wide: boolean): CSSProperties => {
  if (wide) {
    return width >= 480
      ? { left: 116, top: 18, width: 142 }
      : { left: 62, top: 10, width: 108 };
  }
  return width >= 230
    ? { right: 14, top: 18, width: 142 }
    : { right: 8, top: 8, width: 104 };
};

function RewindsCard({
  value,
  view,
}: Readonly<{ value: Rewinds; view: LisView }>) {
  const { z, w, t, n, short, data, text } = view;
  const wind = useWind();
  const wide = z === "2x1";
  const tops = value.episodes.flatMap((episode) =>
    episode.top ? [episode.top] : []
  );
  const best = [...tops].sort((a, b) => b.rewinds - a.rewinds)[0];
  const scene = best ? sceneIndex(data, best) : 0;
  const shown = Math.round(
    value.total * Math.max(0, (wind.progress - LOW) / (1 - LOW))
  );
  const most = Math.max(...value.episodes.map((item) => item.rewinds), 1);
  return (
    <div className={cn("lis-rewind", { "lis-rw": wind.back })}>
      <div className="lis-cutb" style={ragged(w, 168, 8, [3, 3, 3, 3])}>
        <div className="lis-rs lis-cv">
          <SceneArt index={scene} />
        </div>
        <div className="lis-leak" />
      </div>
      <Selection />
      <Vortex view={view} wind={wind} style={vortexStyle(w, wide)} />
      <i className="lis-qr" />
      <button
        type="button"
        className="lis-wind"
        aria-label={`${t("widget_lis_rewinds")} ${n(value.total)}`}
        onClick={wind.wind}
      >
        <span className="lis-rwn lis-wob">
          <b data-fit="30">{n(shown)}</b>
          <span className="lis-lab">{t("widget_lis_rewinds")}</span>
        </span>
      </button>
      {wide && (
        <div className="lis-bars lis-rov">
          {value.episodes.map((episode, i) => {
            const top = episode.top;
            const rows: [string, string][] = top?.rewinds
              ? [[text.sc[sceneIndex(data, top)] ?? "", n(top.rewinds)]]
              : [];
            const notes = top ? [] : [t("widget_lis_not_reached")];
            const title = text.ept[i] ?? "";
            const heading = t("widget_lis_episode", { number: i + 1 });
            return (
              <button
                type="button"
                key={title}
                className="lis-host"
                tabIndex={i ? -1 : 0}
                aria-label={spoken(
                  `${heading} ${n(episode.rewinds)}, ${title}`,
                  rows,
                  notes
                )}
                onClick={wind.wind}
              >
                <span data-fit="9">{short(episode.rewinds)}</span>
                <i
                  style={{
                    height: Math.round((episode.rewinds / most) * BAR_PX),
                  }}
                />
                <small>{i + 1}</small>
                <Tip title={title} rows={rows} notes={notes} />
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}

export const LisRewindsWidget = lisWidget({
  type: "g_lis_rewinds",
  read: readRewinds,
  render: (value, view) => <RewindsCard value={value} view={view} />,
});
