import type { WidgetProps } from "../widget-props";
import {
  HadesWidget,
  HxSprite,
  hxFrameSize,
  type HadesView,
} from "./hades-widget";

const POOL_FALLBACK = { w: 466, h: 219 };
const BANNER_RATIO = 136 / 768;
const WIDE_WIDTH = 860;
const WIDE_HEIGHT = 352;
const WIDE_BANNER_WIDTH = 828;
const WIDE_POOL_HEIGHT = 214;
const SHORT_HEIGHT = 168;
const SHORT_POOL_OFFSET = 84;
const SHORT_GAP = 16;

const label = ({ sample, text }: HadesView) =>
  `${text.G("death")}: ${sample.profile.deaths} ${text.L("deaths").toLowerCase()}`;

function render({ sample, size, text, anim }: HadesView) {
  const pool = hxFrameSize(anim("deathPool")) ?? POOL_FALLBACK;
  const deaths = text.N(sample.profile.deaths);
  if (size === "3x2") {
    const bannerHeight = Math.round(WIDE_BANNER_WIDTH * BANNER_RATIO);
    const poolHeight = WIDE_POOL_HEIGHT;
    const poolWidth = Math.round((pool.w * poolHeight) / pool.h);
    return (
      <>
        <div
          className="hx-abs dpool"
          style={{
            left: (WIDE_WIDTH - poolWidth) / 2,
            top: WIDE_HEIGHT - poolHeight + 4,
            width: poolWidth,
            height: poolHeight,
          }}
        >
          <HxSprite name="deathPool" w={poolWidth} h={poolHeight} mode="loop" />
        </div>
        <div
          className="hx-abs"
          style={{
            left: (WIDE_WIDTH - WIDE_BANNER_WIDTH) / 2,
            top: -6,
            width: WIDE_BANNER_WIDTH,
            height: bannerHeight,
          }}
        >
          <HxSprite
            name="deathBG"
            w={WIDE_BANNER_WIDTH}
            h={bannerHeight}
            mode="once"
          />
          <div className="dmsg f-title" style={{ fontSize: 35 }}>
            {text.G("death")}
          </div>
        </div>
        <div
          className="dcount a"
          style={{ top: bannerHeight - 40, alignItems: "center" }}
        >
          <span className="n f-title num" style={{ fontSize: 44 }}>
            {deaths}
          </span>
          <span className="l f-ui" style={{ fontSize: 20 }}>
            {text.L("deaths")}
          </span>
        </div>
      </>
    );
  }
  const poolWidth = Math.round((pool.w * SHORT_HEIGHT) / pool.h);
  const bannerLeft = poolWidth - SHORT_POOL_OFFSET;
  const bannerWidth = WIDE_WIDTH - bannerLeft - SHORT_GAP;
  const bannerHeight = Math.round(bannerWidth * BANNER_RATIO);
  return (
    <>
      <div
        className="hx-abs dpool"
        style={{ left: -14, top: 4, width: poolWidth, height: SHORT_HEIGHT }}
      >
        <HxSprite name="deathPool" w={poolWidth} h={SHORT_HEIGHT} mode="loop" />
      </div>
      <div
        className="hx-abs"
        style={{
          left: bannerLeft,
          top: -4,
          width: bannerWidth,
          height: bannerHeight,
        }}
      >
        <HxSprite name="deathBG" w={bannerWidth} h={bannerHeight} mode="once" />
        <div className="dmsg f-title" style={{ fontSize: 24 }}>
          {text.G("death")}
        </div>
      </div>
      <div
        className="dcount k31 a"
        style={{
          left: bannerLeft,
          top: bannerHeight - 34,
          bottom: "auto",
          alignItems: "center",
        }}
      >
        <span className="n f-title num" style={{ fontSize: 54 }}>
          {deaths}
        </span>
        <span className="l f-ui" style={{ fontSize: 22 }}>
          {text.L("deaths")}
        </span>
      </div>
    </>
  );
}

export function HxDeathsWidget(props: Readonly<WidgetProps>) {
  return (
    <HadesWidget
      {...props}
      type="g_hades_deaths"
      label={label}
      render={render}
    />
  );
}
