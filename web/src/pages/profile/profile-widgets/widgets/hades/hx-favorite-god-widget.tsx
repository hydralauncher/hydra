import type { WidgetProps } from "../widget-props";
import {
  GODLIST,
  GOD_COLOR,
  ORB_ORIGIN,
  NO_PICKS_GOD_COUNT,
} from "./hades-constants";
import type { HadesSample } from "./hades-types";
import { HxGoldFrame } from "./hx-frames";
import {
  HadesWidget,
  HxSprite,
  HxTip,
  hxFrameSize,
  type HadesView,
} from "./hades-widget";

const FALLBACK_COLOR = [255, 214, 49] as const;
const RANK_FALLBACK_COLOR = [200, 200, 200] as const;
const FRAME_BORDER = 30;
const PORTRAIT = {
  wide: { left: -20, bottom: -63, height: 470 },
  small: { left: -101, bottom: -53, height: 420 },
};
const ORB_FRAME = { w: 180, h: 405 };
const ORB_HEIGHT_RATIO = 3.7;
const ORB_ICON_RATIO = 0.36;
const ORB_FLARE_RATIO = 1.25;
const ORB_GLOBE = { x: 0.51, y: 0.763 };
const MIN_BAR = 4;

export const godRank = (sample: HadesSample) =>
  GODLIST.map((id) => ({ id, n: sample.gods[id] || 0 })).sort(
    (a, b) => b.n - a.n
  );

const label = ({ sample, text }: HadesView) => {
  const top = godRank(sample)[0];
  return top?.n
    ? `${text.L("favGod")}: ${text.R("god", top.id)}, ${text.L("picked", { n: text.N(top.n) })}`
    : text.L("noPicks");
};

function Orb({
  id,
  height,
  left,
  top,
  view,
}: Readonly<{
  id: string;
  height: number;
  left: number;
  top: number;
  view: HadesView;
}>) {
  const frame = hxFrameSize(view.anim(`orb:${id}`)) ?? ORB_FRAME;
  if (!view.anim(`orb:${id}`)) return null;
  const w = Math.round((height * frame.w) / frame.h);
  const gx = ORB_GLOBE.x * w;
  const gy = ORB_GLOBE.y * height;
  const icon = Math.round(w * ORB_ICON_RATIO);
  const flare = Math.round(w * ORB_FLARE_RATIO);
  return (
    <div
      className="orb"
      style={{
        left,
        top,
        width: w,
        height,
        marginLeft: -w * ORB_ORIGIN.x,
        marginTop: -height * ORB_ORIGIN.y,
      }}
    >
      <HxSprite name={`orb:${id}`} w={w} h={height} mode="loop" />
      <HxSprite
        name={`spin:${id}`}
        w={icon}
        h={icon}
        mode="loop"
        style={{
          position: "absolute",
          left: gx - icon / 2,
          top: gy - icon / 2,
        }}
      />
      <HxSprite
        name="flare"
        w={flare}
        h={flare}
        mode="loop"
        className="add orbfl"
        style={{
          position: "absolute",
          left: gx - flare / 2,
          top: gy - flare / 2 + 6,
        }}
      />
    </div>
  );
}

function render(view: HadesView) {
  const { sample, size, text, I } = view;
  const rank = godRank(sample);
  const top = rank[0];
  const wide = size === "4x2";
  if (!top?.n) {
    return (
      <div className="fg-none">
        <div className="syms">
          {GODLIST.slice(0, NO_PICKS_GOD_COUNT).map((id) => (
            <img key={id} src={I(`sym:${id}`)} alt="" />
          ))}
        </div>
        <div className="t f-title">{text.L("noPicks")}</div>
      </div>
    );
  }
  const color = GOD_COLOR[top.id] ?? FALLBACK_COLOR;
  const rgb = color.join(",");
  const max = Math.max(1, rank[0].n);
  const size2 = wide ? 170 : 150;
  const orbHeight = Math.round(size2 * ORB_HEIGHT_RATIO);
  const godName = text.R("god", top.id);
  return (
    <>
      <div className={`fg-main ${wide ? "w" : ""}`}>
        <div className="lb f-ui">{text.L("favGod")}</div>
        <div className="gn" style={{ color: `rgb(${rgb})` }}>
          {godName}
        </div>
        <div className="pk" style={{ width: size2, height: size2 }}>
          <Orb
            id={top.id}
            height={orbHeight}
            left={size2 / 2}
            top={size2 * 0.68}
            view={view}
          />
        </div>
        <div className="ct f-ui num">
          {text.L("picked", { n: text.N(top.n) })}
        </div>
      </div>
      {wide ? (
        <div className="rank">
          {rank.map((god) => {
            const picked = text.L("picked", { n: text.N(god.n) });
            const name = text.R("god", god.id);
            const c = GOD_COLOR[god.id] ?? RANK_FALLBACK_COLOR;
            return (
              <HxTip
                key={god.id}
                className="rr a"
                name={name}
                sub={picked}
                aria-label={`${name}, ${picked}`}
              >
                <img src={I(`sym:${god.id}`)} alt="" />
                <span className="nm f-ui">{name}</span>
                <span className="br">
                  <span
                    style={{
                      width: `${Math.max(MIN_BAR, Math.round((100 * god.n) / max))}%`,
                      backgroundColor: `rgb(${c.join(",")})`,
                    }}
                  />
                </span>
                <span className="ct f-ui num">{text.N(god.n)}</span>
              </HxTip>
            );
          })}
        </div>
      ) : null}
    </>
  );
}

function backdrop({ sample, size, I }: HadesView) {
  const top = godRank(sample)[0];
  const wide = size === "4x2";
  let background = "#0d0b0e";
  if (top?.n) {
    const rgb = (GOD_COLOR[top.id] ?? FALLBACK_COLOR).join(",");
    background = `radial-gradient(ellipse at ${wide ? "24%" : "26%"} 75%, rgba(${rgb},.30) 0%, rgba(${rgb},.07) 45%, transparent 72%),#0d0b0e`;
  }
  return (
    <>
      <div className="fg-scene" style={{ background }}>
        {top?.n ? (
          <img
            className="fg-port"
            src={I(`god:${top.id}`)}
            alt=""
            style={wide ? PORTRAIT.wide : PORTRAIT.small}
          />
        ) : null}
      </div>
      <HxGoldFrame border={FRAME_BORDER} />
    </>
  );
}

export function HxFavoriteGodWidget(props: Readonly<WidgetProps>) {
  return (
    <HadesWidget
      {...props}
      type="g_hades_favorite_god"
      label={label}
      render={render}
      backdrop={backdrop}
    />
  );
}
