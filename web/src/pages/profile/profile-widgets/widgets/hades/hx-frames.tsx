type Point = readonly [number, number];

const PLUM_ART = { w: 654, h: 612 };
const PLUM_SLICE = 84;
const PLUM_BLEED = { top: 16, side: 40, bottom: 24 };
const PLUM_CORNER = { w: 124, h: 80 };
const PLUM_PANEL_CUT = { w: 68, top: 52, bottom: 60 };
const PLUM_CORNER_OFFSET_PX = 2;
const PLUM_TOP_ORNAMENT: readonly Point[] = [
  [0, 0],
  [120, 0],
  [120, 12],
  [110, 14],
  [76, 15],
  [72, 20],
  [62, 22],
  [58, 32],
  [54, 42],
  [45, 48],
  [32, 50],
  [31, 62],
  [24, 68],
  [12, 66],
  [6, 56],
  [1, 30],
];
const PLUM_BOTTOM_ORNAMENT: readonly Point[] = [
  [10, 2],
  [24, 0],
  [32, 6],
  [34, 18],
  [46, 26],
  [56, 34],
  [60, 48],
  [70, 50],
  [76, 58],
  [118, 62],
  [118, 68],
  [84, 71],
  [70, 74],
  [56, 80],
  [4, 78],
  [1, 58],
  [4, 13],
];

const GOLD_LINE = { top: 52, side: 68, bottom: 60, width: 16 };
const GOLD_LINE_GAP_PX = 8;

const RUN_SCALE = 0.4;
const RUN_CORNER = { h: 224, left: 140, right: 160 };
const RUN_LEFT_ORNAMENT: readonly Point[] = [
  [0, 74],
  [8, 66],
  [18, 58],
  [16, 48],
  [24, 46],
  [38, 50],
  [46, 34],
  [60, 22],
  [80, 18],
  [96, 20],
  [104, 32],
  [118, 36],
  [126, 44],
  [134, 66],
  [134, 76],
  [128, 80],
  [137, 104],
  [134, 112],
  [128, 118],
  [130, 144],
  [122, 142],
  [128, 180],
  [124, 186],
  [118, 176],
  [118, 200],
  [112, 214],
  [104, 200],
  [96, 198],
  [90, 180],
  [92, 166],
  [86, 160],
  [85, 136],
  [90, 124],
  [72, 125],
  [62, 116],
  [56, 106],
  [36, 92],
  [30, 84],
  [18, 80],
  [6, 80],
];
const RUN_RIGHT_ORNAMENT: readonly Point[] = [
  [78, 34],
  [66, 44],
  [59, 66],
  [60, 80],
  [58, 108],
  [66, 114],
  [64, 144],
  [70, 140],
  [66, 160],
  [68, 180],
  [74, 174],
  [75, 216],
  [84, 204],
  [96, 200],
  [102, 180],
  [101, 166],
  [108, 160],
  [110, 140],
  [104, 122],
  [108, 108],
  [118, 106],
  [122, 112],
  [124, 122],
  [138, 124],
  [148, 112],
  [160, 90],
  [160, 68],
  [154, 62],
  [156, 46],
  [148, 44],
  [144, 30],
  [140, 18],
  [124, 4],
  [110, 4],
  [98, 8],
  [96, 24],
  [88, 32],
];

const polygon = (points: readonly Point[]) =>
  `polygon(${points.map(([x, y]) => `${x}px ${y}px`).join(",")})`;

const scaled = (points: readonly Point[], scale: number, mirrorWidth = 0) =>
  polygon(
    points.map(([x, y]) => [
      mirrorWidth ? (mirrorWidth - x) * scale : x * scale,
      y * scale,
    ])
  );

function PlumCorners({ scale }: Readonly<{ scale: number }>) {
  const size = {
    width: PLUM_CORNER.w * scale,
    height: PLUM_CORNER.h * scale,
    backgroundSize: `${PLUM_ART.w * scale}px ${PLUM_ART.h * scale}px`,
  };
  const offset = PLUM_CORNER_OFFSET_PX;
  return (
    <>
      <span
        className="hx-corner"
        style={{
          ...size,
          left: offset,
          top: offset,
          backgroundPosition: "0 0",
          clipPath: scaled(PLUM_TOP_ORNAMENT, scale),
        }}
      />
      <span
        className="hx-corner"
        style={{
          ...size,
          right: offset,
          top: offset,
          backgroundPosition: "100% 0",
          clipPath: scaled(PLUM_TOP_ORNAMENT, scale, PLUM_CORNER.w),
        }}
      />
      <span
        className="hx-corner"
        style={{
          ...size,
          left: offset,
          bottom: offset,
          backgroundPosition: "0 100%",
          clipPath: scaled(PLUM_BOTTOM_ORNAMENT, scale),
        }}
      />
      <span
        className="hx-corner"
        style={{
          ...size,
          right: offset,
          bottom: offset,
          backgroundPosition: "100% 100%",
          clipPath: scaled(PLUM_BOTTOM_ORNAMENT, scale, PLUM_CORNER.w),
        }}
      />
    </>
  );
}

const cutCorners = (scale: number) => {
  const x = PLUM_PANEL_CUT.w * scale;
  const top = PLUM_PANEL_CUT.top * scale;
  const bottom = PLUM_PANEL_CUT.bottom * scale;
  const right = `calc(100% - ${x}px)`;
  const low = `calc(100% - ${bottom}px)`;
  return `polygon(${x}px 0, ${right} 0, ${right} ${top}px, 100% ${top}px, 100% ${low}, ${right} ${low}, ${right} 100%, ${x}px 100%, ${x}px ${low}, 0 ${low}, 0 ${top}px, ${x}px ${top}px)`;
};

export function HxPlumFrame({ border }: Readonly<{ border: number }>) {
  const scale = border / PLUM_SLICE;
  return (
    <div className="hx-plum hx-plum--filled">
      <div
        className="hx-plum-panel"
        style={{
          clipPath: cutCorners(scale),
          top: -PLUM_BLEED.top * scale,
          left: -PLUM_BLEED.side * scale,
          right: -PLUM_BLEED.side * scale,
          bottom: -PLUM_BLEED.bottom * scale,
          borderWidth: border,
          borderImage: `var(--plum) ${PLUM_SLICE} fill / ${border}px stretch`,
        }}
      />
      <PlumCorners scale={scale} />
    </div>
  );
}

export function HxGoldFrame({ border }: Readonly<{ border: number }>) {
  const scale = border / PLUM_SLICE;
  const top = GOLD_LINE.top * scale;
  const side = GOLD_LINE.side * scale;
  const bottom = GOLD_LINE.bottom * scale;
  const width = GOLD_LINE.width * scale;
  const ring = (inset: number) => {
    const x = side + inset;
    const y = top + inset;
    const right = `calc(100% - ${side + inset}px)`;
    const low = `calc(100% - ${bottom + inset}px)`;
    return [
      `${x}px ${y}px`,
      `${right} ${y}px`,
      `${right} ${low}`,
      `${x}px ${low}`,
      `${x}px ${y}px`,
    ].join(",");
  };
  return (
    <div className="hx-plum">
      <div
        className="hx-plum-panel"
        style={{
          top: GOLD_LINE_GAP_PX - top,
          left: GOLD_LINE_GAP_PX - side,
          right: GOLD_LINE_GAP_PX - side,
          bottom: GOLD_LINE_GAP_PX - bottom,
          borderWidth: border,
          borderImage: `var(--plum) ${PLUM_SLICE} / ${border}px stretch`,
          clipPath: `polygon(evenodd, ${ring(0)}, ${ring(width)})`,
        }}
      />
      <PlumCorners scale={scale} />
    </div>
  );
}

export function HxRunFrame() {
  const corner = { height: RUN_CORNER.h * RUN_SCALE };
  return (
    <div className="hx-run">
      <span className="hx-run-bottom" />
      <span className="hx-run-left" />
      <span className="hx-run-right" />
      <span className="hx-run-top" />
      <span
        className="hx-run-corner"
        style={{
          ...corner,
          left: 0,
          width: RUN_CORNER.left * RUN_SCALE,
          backgroundPosition: "0 0",
          clipPath: scaled(RUN_LEFT_ORNAMENT, RUN_SCALE),
        }}
      />
      <span
        className="hx-run-corner"
        style={{
          ...corner,
          right: 0,
          width: RUN_CORNER.right * RUN_SCALE,
          backgroundPosition: "100% 0",
          clipPath: scaled(RUN_RIGHT_ORNAMENT, RUN_SCALE),
        }}
      />
    </div>
  );
}
