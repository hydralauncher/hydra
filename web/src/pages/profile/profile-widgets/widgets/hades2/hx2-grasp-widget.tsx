import type { CSSProperties } from "react";
import type { WidgetProps } from "../widget-props";
import {
  BONE_SHEET,
  BONE_X,
  HAND_BACKING,
  HAND_BONES,
  HAND_BUTTON,
  HAND_VIDEO,
  type HandRect,
} from "./hades2-constants";
import { Hx2Img, Hx2Video } from "./hades2-media";
import { Hx2Stage } from "./hades2-parts";
import { Hades2Widget, Hx2Tip, type Hades2View } from "./hades2-widget";

const SCALE = 0.44;
const CARD_WIDTH = 276;
const CARD_HEIGHT = 536;
const HAND_WIDTH = 614;
const HAND_HEIGHT = 1080;
const FOREARM_DROP = 64;
const COUNTER = { x: 138, y: 92 };
const RING_RADIUS = 142.5;
const RING_STROKE = 25;
const RING_SPAN = 270;
const RING_START = 135;
const MAX_GAP = 2.4;
const GAP_RATIO = 0.25;
const LIT = "rgb(85,214,161)";
const DARK = "rgb(0,15,25)";
const DIM = "rgb(39,63,62)";
const RING_OFF = "rgb(47,79,79)";

const ORIGIN = {
  x: (CARD_WIDTH - HAND_WIDTH * SCALE) / 2,
  y: CARD_HEIGHT - HAND_HEIGHT * SCALE + FOREARM_DROP,
};

const place = (rect: HandRect): CSSProperties => ({
  left: Number((ORIGIN.x + rect[0] * SCALE).toFixed(1)),
  top: Number((ORIGIN.y + rect[1] * SCALE).toFixed(1)),
  width: Number((rect[2] * SCALE).toFixed(1)),
  height: Number((rect[3] * SCALE).toFixed(1)),
});

const label = ({ data, text }: Hades2View) =>
  `${text.L("grasp")}: ${data.arcana.used}/${data.arcana.grasp}`;

const point = (radius: number, degrees: number) => {
  const radians = (degrees * Math.PI) / 180;
  return [
    (COUNTER.x + radius * Math.cos(radians)).toFixed(2),
    (COUNTER.y + radius * Math.sin(radians)).toFixed(2),
  ];
};

function Bones({ view, sheet }: Readonly<{ view: Hades2View; sheet: string }>) {
  const { used, grasp } = view.data.arcana;
  const image = `url(${JSON.stringify(sheet)})`;
  const size = `${BONE_SHEET[0] * SCALE}px ${BONE_SHEET[1] * SCALE}px`;
  return (
    <>
      {HAND_BONES.map((rect, index) => {
        const offset = BONE_X[index];
        if (!rect || offset === null) return null;
        const bone = index + 1;
        let color = DIM;
        if (bone <= used) color = LIT;
        else if (bone <= grasp) color = DARK;
        const position = `${-offset * SCALE}px 0`;
        return (
          <i
            key={bone}
            className={bone <= used ? "bone on" : "bone"}
            style={{
              ...place(rect),
              backgroundColor: color,
              WebkitMaskImage: image,
              maskImage: image,
              WebkitMaskSize: size,
              maskSize: size,
              WebkitMaskPosition: position,
              maskPosition: position,
              WebkitMaskRepeat: "no-repeat",
              maskRepeat: "no-repeat",
            }}
          />
        );
      })}
    </>
  );
}

function Ring({ used, grasp }: Readonly<{ used: number; grasp: number }>) {
  const count = Math.max(1, grasp);
  const radius = RING_RADIUS * SCALE;
  const span = RING_SPAN / count;
  const gap = Math.min(MAX_GAP, span * GAP_RATIO);
  return (
    <svg
      className="ring"
      width={CARD_WIDTH}
      height={CARD_HEIGHT}
      viewBox={`0 0 ${CARD_WIDTH} ${CARD_HEIGHT}`}
      fill="none"
      strokeWidth={(RING_STROKE * SCALE).toFixed(1)}
    >
      {Array.from({ length: count }, (_, index) => {
        const [x0, y0] = point(radius, RING_START + index * span + gap / 2);
        const [x1, y1] = point(
          radius,
          RING_START + (index + 1) * span - gap / 2
        );
        return (
          <path
            key={index}
            d={`M${x0} ${y0} A${radius} ${radius} 0 0 1 ${x1} ${y1}`}
            stroke={index < used ? LIT : RING_OFF}
          />
        );
      })}
    </svg>
  );
}

function render(view: Hades2View) {
  const { text, reduced } = view;
  const { used, grasp } = view.data.arcana;
  const bones = view.src("arc/bones.webp");
  const button: CSSProperties = {
    left: Number((COUNTER.x - 131 * SCALE + HAND_BUTTON[0] * SCALE).toFixed(1)),
    top: Number((COUNTER.y - 129 * SCALE + HAND_BUTTON[1] * SCALE).toFixed(1)),
    width: Number((HAND_BUTTON[2] * SCALE).toFixed(1)),
    height: Number((HAND_BUTTON[3] * SCALE).toFixed(1)),
  };
  return (
    <Hx2Stage view={view}>
      <Hx2Img
        className="hb"
        src={view.src("arc/handback.webp")}
        style={place(HAND_BACKING)}
      />
      {bones ? <Bones view={view} sheet={bones} /> : null}
      <Hx2Video
        className="gh"
        src={view.src("arc/hand.mp4")}
        poster={view.src("arc/hand.jpg")}
        reduced={reduced}
        style={place(HAND_VIDEO)}
      />
      <Ring used={used} grasp={grasp} />
      <Hx2Img
        className="gb"
        src={view.src("arc/graspbtn.webp")}
        style={button}
      />
      <Hx2Tip
        as="div"
        className="gc num a"
        style={{ left: COUNTER.x - 50, top: COUNTER.y - 16 }}
        name={text.L("grasp")}
        sub={`${used} / ${grasp}`}
      >
        <b>{used}</b>/{grasp}
        <small>{text.L("grasp")}</small>
      </Hx2Tip>
    </Hx2Stage>
  );
}

export function HxGraspWidget(props: Readonly<WidgetProps>) {
  return (
    <Hades2Widget
      {...props}
      type="g_hades2_grasp"
      label={label}
      render={render}
    />
  );
}
