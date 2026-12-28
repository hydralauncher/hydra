const TAU = Math.PI * 2;
const BAR_RADIUS = 3;
export const THUMB_RADIUS = 8;
const STEP_PX = 3;
const TOP_GAP = 1;
/** Bars shorter than this get a lower wave, so it never looks like a spike. */
const FULL_HEIGHT_LENGTH = 110;
const QUIET_SHARE = 0.3;
/** Higher closes the wave more gently at both ends. */
const CLOSING_CURVE = 1.3;
/** The share of the room the wave rests at. The swells go above and below it. */
const RESTING_SHARE = 0.56;
const LONG_SWELL_SHARE = 0.3;
const SHORT_SWELL_SHARE = 0.14;
/** How much faster the short swells travel than the long ones. */
const SHORT_SWELL_PACE = 1.6;

interface Layer {
  long: number;
  short: number;
  speed: number;
  offset: number;
}

export const FRONT: Layer = { long: 150, short: 83, speed: 2.1, offset: 0 };
export const BACK: Layer = { long: 118, short: 61, speed: 1.5, offset: 2 };

export interface WaveFrame {
  width: number;
  height: number;
  /** Share of the song played, 0 to 1. */
  progress: number;
  seconds: number;
  /** Loudness, 0 to 1. */
  level: number;
  /** 0 is a flat bar, 1 the full wave. */
  lift: number;
}

export const barCenter = (height: number) => height - THUMB_RADIUS - 1;

export const thumbX = ({ width, progress }: WaveFrame) =>
  THUMB_RADIUS + progress * Math.max(0, width - THUMB_RADIUS * 2);

/** A bar whose top edge swells. The swell closes at the start and the thumb. */
export function wavePath(frame: WaveFrame, layer: Layer) {
  const { height, seconds, level, lift } = frame;
  const end = thumbX(frame);
  const center = barCenter(height);
  const top = center - BAR_RADIUS;
  const bottom = center + BAR_RADIUS;
  const room =
    Math.max(0, top - TOP_GAP) *
    Math.min(1, end / FULL_HEIGHT_LENGTH) *
    lift *
    (QUIET_SHARE + (1 - QUIET_SHARE) * level);
  const phase = seconds * layer.speed + layer.offset;

  let path = `M${end.toFixed(1)} ${bottom}L${BAR_RADIUS} ${bottom}A${BAR_RADIUS} ${BAR_RADIUS} 0 0 1 ${BAR_RADIUS} ${top}`;
  for (let x = BAR_RADIUS; x < end; x += STEP_PX) {
    const along = (x - BAR_RADIUS) / (end - BAR_RADIUS);
    const closed = Math.sin(Math.PI * along) ** CLOSING_CURVE;
    const swell =
      RESTING_SHARE +
      LONG_SWELL_SHARE * Math.sin((x / layer.long) * TAU - phase) +
      SHORT_SWELL_SHARE *
        Math.sin((x / layer.short) * TAU - phase * SHORT_SWELL_PACE);
    path += `L${x.toFixed(1)} ${(top - room * closed * swell).toFixed(2)}`;
  }
  return `${path}L${end.toFixed(1)} ${top}Z`;
}
