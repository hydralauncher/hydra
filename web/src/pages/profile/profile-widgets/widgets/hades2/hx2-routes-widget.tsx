import type { WidgetProps } from "../widget-props";
import { NAT } from "./hades2-constants";
import { Hx2Img } from "./hades2-media";
import { StatBar } from "./hades2-parts";
import { Hades2Widget, type Hades2View } from "./hades2-widget";
import type { Hades2Route } from "./hades2-types";

const ROUTES: readonly Hades2Route[] = ["underworld", "surface"];
const SEAL: Record<Hades2Route, string> = {
  underworld: "Underworld",
  surface: "Surface",
};
const SCENE: Record<Hades2Route, string> = {
  underworld: "bg/VictoryScreenUnderworld.jpg",
  surface: "bg/VictoryScreenSurface.jpg",
};
const NAME_KEY: Record<Hades2Route, string> = {
  underworld: "BountyBoard_UnderworldRun",
  surface: "BountyBoard_SurfaceRun",
};

const label = ({ data, text }: Hades2View) =>
  `${text.L("underworld")} ${text.N(data.routes.clears.underworld)}, ${text.L("surface")} ${text.N(data.routes.clears.surface)} ${text.L("clears").toLowerCase()}`;

interface MedallionProps {
  view: Hades2View;
  route: Hades2Route;
  size: number;
  left: number;
  top: number;
}

function Medallion({ view, route, size, left, top }: Readonly<MedallionProps>) {
  return (
    <div className="med a" style={{ width: size, height: size, left, top }}>
      <Hx2Img src={view.src(`biome/disc_${SEAL[route]}.webp`)} />
      <Hx2Img src={view.src("biome/ring.webp")} />
      <Hx2Img className="hi" src={view.src("biome/ring_hi.webp")} />
    </div>
  );
}

interface HalfProps {
  view: Hades2View;
  route: Hades2Route;
  left: number;
  width: number;
  tall: boolean;
}

function Half({ view, route, left, width, tall }: Readonly<HalfProps>) {
  const { data, text } = view;
  const clears = data.routes.clears[route];
  const fastest = data.routes.fastest[route];
  const fear = data.routes.fear[route];
  const name = text.G(NAME_KEY[route]);
  const bars = (barWidth: number) => (
    <>
      <StatBar
        view={view}
        label={text.L("fastest")}
        value={fastest ? text.time(fastest) : "—"}
        width={barWidth}
        icon="time"
      />
      <StatBar
        view={view}
        label={text.L("fear")}
        value={fear ?? "—"}
        width={barWidth}
        icon="fear"
      />
    </>
  );
  return (
    <div
      className={tall ? "half half--tall" : "half half--wide"}
      style={{ left, width }}
    >
      <Hx2Img className="cover" src={view.src(SCENE[route])} />
      <div className="sh2" />
      {tall ? (
        <>
          <Medallion
            view={view}
            route={route}
            size={116}
            left={(width - 116) / 2}
            top={10}
          />
          <div className="summary">
            <div className="rn a">{name}</div>
            <div className="big num a">{text.N(clears)}</div>
            <div className="lb a">{text.L("clears")}</div>
          </div>
          <div className="bars">{bars(width - 28)}</div>
        </>
      ) : (
        <>
          <Medallion view={view} route={route} size={128} left={14} top={20} />
          <div className="summary summary--wide">
            <div className="rn a">{name}</div>
            <div className="big num a">
              {text.N(clears)} <span className="lb">{text.L("clears")}</span>
            </div>
          </div>
          <div className="bars bars--wide">{bars(196)}</div>
        </>
      )}
    </div>
  );
}

function render(view: Hades2View) {
  const tall = view.size === "2x2";
  const width = NAT[tall ? "2x2" : "4x1"][0] / 2;
  return (
    <>
      {ROUTES.map((route, index) => (
        <Half
          key={route}
          view={view}
          route={route}
          left={index * width}
          width={width}
          tall={tall}
        />
      ))}
      <div className="seam" style={{ left: width - 1 }} />
    </>
  );
}

export function HxRoutesWidget(props: Readonly<WidgetProps>) {
  return (
    <Hades2Widget
      {...props}
      type="g_hades2_routes"
      label={label}
      render={render}
    />
  );
}
