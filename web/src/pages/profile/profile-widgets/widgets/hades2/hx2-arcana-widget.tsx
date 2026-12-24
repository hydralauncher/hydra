import type { CSSProperties } from "react";
import type { WidgetProps } from "../widget-props";
import {
  CARD_NUMBER,
  NAT,
  TIP_DEFAULT_COLOR,
  TIP_LOCKED_COLOR,
} from "./hades2-constants";
import { Hx2Img, Hx2Video } from "./hades2-media";
import { BannerLabel, coverRect } from "./hades2-parts";
import { Hades2Widget, Hx2Tip, type Hades2View } from "./hades2-widget";
import type { Hades2Card } from "./hades2-types";

const DEGREES = 360;
const CARD_RATIO = 1071 / 689;
const MAX_LISTED = 9;
const PERSPECTIVE_RATIO = 3.6;
const BACKDROP = { width: 1920, height: 1080, left: 1040, top: 650 };
const GLOBE_RADIUS = 348;

const countOn = (cards: readonly Hades2Card[]) =>
  cards.filter((card) => card.on).length;

const label = ({ data, text }: Hades2View) => {
  const { arcana } = data;
  return `${text.G("CardTable")}: ${text.L("cards", { a: countOn(arcana.cards), b: arcana.cards.length })}, ${text.L("grasp")} ${arcana.used}/${arcana.grasp}`;
};

const cardSource = (view: Hades2View, card: Hades2Card) => {
  const back = "arc/cardback.webp";
  const number = CARD_NUMBER[card.id];
  if (!card.on || !number) return view.src(back);
  const lit = `arc/card${number}.webp`;
  const dim = `arc/card${number}_inactive.webp`;
  return card.eq ? view.src(lit, dim, back) : view.src(dim, lit, back);
};

interface ArcanaCardProps {
  view: Hades2View;
  card: Hades2Card;
  angle: number;
  radius: number;
}

function ArcanaCard({ view, card, angle, radius }: Readonly<ArcanaCardProps>) {
  const { text } = view;
  const name = card.on ? text.T("arc", card.id) : "? ? ?";
  const state = card.on ? (card.eq ? "eq" : "off") : "lock";
  const prefix = card.eq ? `${text.L("equipped")} · ` : "";
  const sub = card.on
    ? `${prefix}${text.L("grasp")} ${card.cost}`
    : text.L("locked");
  return (
    <div
      className="po"
      style={{
        transform: `rotateY(${angle}deg) translateZ(${radius}px) rotateY(${-angle}deg)`,
      }}
    >
      <Hx2Tip
        className={`cd ${state}`}
        name={name ?? card.id}
        sub={sub}
        body={card.on ? text.T("arc", card.id, "d") : null}
        color={card.eq ? TIP_DEFAULT_COLOR : TIP_LOCKED_COLOR}
      >
        <Hx2Img src={cardSource(view, card)} />
      </Hx2Tip>
    </div>
  );
}

function render(view: Hades2View) {
  const { data, size, text, reduced } = view;
  const { arcana } = data;
  const total = Math.max(arcana.cards.length, 1);
  const wide = size === "4x3";
  const scale = wide ? 0.6 : 0.5;
  const [natW, natH] = NAT[size];
  const cx = (wide ? 624 : 284) + (view.width - natW) / 2;
  const cy = (wide ? 320 : 350) + (view.height - natH) / 2;
  const backdrop = coverRect(
    {
      left: cx - BACKDROP.left * scale,
      top: cy - BACKDROP.top * scale,
      width: BACKDROP.width * scale,
      height: BACKDROP.height * scale,
    },
    view,
    cx,
    cy
  );
  const globe = Math.round(GLOBE_RADIUS * scale * backdrop.scale);
  const radius = wide ? 680 : 430;
  const cardWidth = wide ? 86 : 74;
  const cardHeight = Math.round(cardWidth * CARD_RATIO);
  const ringY = cy + (wide ? -12 : 4);
  const equipped = arcana.cards.filter((card) => card.eq);
  const globeImage = view.src("arc/globe.webp");
  const tilt = {
    left: cx,
    top: ringY,
    "--cw": `${cardWidth}px`,
    "--ch": `${cardHeight}px`,
  } as CSSProperties;

  return (
    <>
      <Hx2Video
        className="bgimg"
        src={view.src("arc/arcana_bg.mp4")}
        poster={view.src("arc/arcana_bg.jpg")}
        reduced={reduced}
        style={backdrop.style}
      />
      <div
        className="ab"
        style={{
          inset: 0,
          background: `radial-gradient(ellipse at ${cx}px ${cy}px,transparent 40%,rgba(6,6,8,.55) 80%)`,
        }}
      />
      <div
        className="ttl a"
        style={{
          left: 0,
          width: wide ? 300 : view.width,
          top: wide ? 30 : 16,
        }}
      >
        {text.G("CardTable")}
        <span>
          {text.L("cards", {
            a: countOn(arcana.cards),
            b: arcana.cards.length,
          })}
        </span>
      </div>
      <div
        className="gv num a"
        style={{ left: cx - 90, top: cy - globe * 0.62 }}
      >
        {arcana.used}/{arcana.grasp}
        <small>{text.L("grasp")}</small>
      </div>
      <div
        className="st3"
        style={{
          perspective: Math.round(radius * PERSPECTIVE_RATIO),
          perspectiveOrigin: `${cx}px ${cy - 60}px`,
        }}
      >
        <div className="tilt" style={tilt}>
          <div
            className="globe"
            style={{
              width: globe * 2,
              height: globe * 2,
              left: -globe,
              top: -globe - (ringY - cy),
              backgroundImage: globeImage
                ? `url(${JSON.stringify(globeImage)})`
                : undefined,
            }}
          />
          <div className="spin">
            {arcana.cards.map((card, index) => (
              <ArcanaCard
                key={card.id}
                view={view}
                card={card}
                angle={Number(((index * DEGREES) / total).toFixed(2))}
                radius={radius}
              />
            ))}
          </div>
        </div>
      </div>
      {wide ? (
        <>
          <div className="lmask" />
          <div className="eqp a">
            <BannerLabel view={view} className="ribbon">
              {text.L("equipped")}
            </BannerLabel>
            <div className="eqlist">
              {equipped.slice(0, MAX_LISTED).map((card) => (
                <div key={card.id}>
                  <span>{text.T("arc", card.id)}</span>
                  <b className="num">{card.cost}</b>
                </div>
              ))}
              {equipped.length === 0 ? (
                <div>
                  <span>—</span>
                </div>
              ) : null}
            </div>
          </div>
        </>
      ) : null}
    </>
  );
}

export function HxArcanaWidget(props: Readonly<WidgetProps>) {
  return (
    <Hades2Widget
      {...props}
      type="g_hades2_arcana"
      label={label}
      render={render}
    />
  );
}
