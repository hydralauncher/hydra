import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import cn from "classnames";
import { readRewinds } from "./lis-data";
import { sceneIndex } from "./lis-lookup";
import { lisWidget, type LisView } from "./lis-widget";
import {
  SceneArt,
  Selection,
  Tip,
  ragged,
  spoken,
  tipProps,
} from "./lis-parts";

type Rewinds = NonNullable<ReturnType<typeof readRewinds>>;

const LOW = 0.045;
const BACK_MS = 1700;
const FORWARD_MS = 750;
const HOLD_MS = 180;
const END_POINT: [number, number] = [38.3, 35.2];
const BAR_PX = 88;

function useWind() {
  const path = useRef<SVGPathElement>(null);
  const [progress, setProgress] = useState(1);
  const [back, setBack] = useState(false);
  const state = useRef({ p: 1, dir: 1, hold: 0, frame: 0, at: 0 });

  useEffect(() => () => cancelAnimationFrame(state.current.frame), []);

  const step = (now: number) => {
    const s = state.current;
    const dt = s.at ? Math.min(50, now - s.at) : 16;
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
}: Readonly<{ view: LisView; wind: ReturnType<typeof useWind> }>) {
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
    <svg className="lis-vx" viewBox="0 0 180 166" aria-hidden="true">
      <mask
        id={mask}
        maskUnits="userSpaceOnUse"
        x="-10"
        y="-10"
        width="200"
        height="190"
      >
        <path
          ref={path}
          d={d}
          style={
            progress < 1
              ? { strokeDasharray: `${length * progress} ${length + 20}` }
              : undefined
          }
        />
      </mask>
      <image
        href={view.art.src("vortex")}
        width="180"
        height="166"
        mask={`url(#${mask})`}
      />
      <g transform={`translate(${tip.x} ${tip.y})`}>
        <image
          href={view.art.src("dot")}
          x="-19"
          y="-19"
          width="38"
          height="38"
        />
      </g>
    </svg>
  );
}

function RewindsCard({
  value,
  view,
}: Readonly<{ value: Rewinds; view: LisView }>) {
  const { z, t, n, short, data, text } = view;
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
  const onKey = (event: KeyboardEvent) => {
    if (event.key !== "Enter" && event.key !== " ") return;
    event.preventDefault();
    wind.wind();
  };

  return (
    <div
      className={cn("lis-rewind", { "lis-rw": wind.back })}
      onClick={wind.wind}
    >
      <div
        className="lis-cutb"
        style={ragged(wide ? 356 : 176, 176, 8, [3, 3, 3, 3])}
      >
        <div className="lis-rs lis-cv">
          <SceneArt index={scene} />
        </div>
        <div className="lis-leak" />
      </div>
      <Selection />
      <Vortex view={view} wind={wind} />
      <i className="lis-qr" />
      <div
        className="lis-rwn lis-wob"
        tabIndex={0}
        role="button"
        aria-label={`${t("widget_lis_rewinds")} ${n(value.total)}`}
        onKeyDown={onKey}
      >
        <b>{n(shown)}</b>
        <span className="lis-lab">{t("widget_lis_rewinds")}</span>
      </div>
      {wide && (
        <div className="lis-bars lis-rov">
          {value.episodes.map((episode, i) => {
            const top = episode.top;
            const rows: [string, string][] =
              top && top.rewinds
                ? [[text.sc[sceneIndex(data, top)] ?? "", n(top.rewinds)]]
                : [];
            const notes = top ? [] : [t("widget_lis_not_reached")];
            const title = text.ept[i] ?? "";
            return (
              <div
                key={i}
                className="lis-host"
                {...tipProps(
                  spoken(
                    `${t("widget_lis_episode", { number: i + 1 })} ${n(episode.rewinds)}, ${title}`,
                    rows,
                    notes
                  ),
                  i
                )}
              >
                <span>{short(episode.rewinds)}</span>
                <i
                  style={{
                    height: Math.round((episode.rewinds / most) * BAR_PX),
                  }}
                />
                <small>{i + 1}</small>
                <Tip title={title} rows={rows} notes={notes} />
              </div>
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
