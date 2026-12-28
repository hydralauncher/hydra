import { GOD_DIM, GOD_FACE } from "./hades-constants";

const FALLBACK_DIM = [560, 560] as const;
const FALLBACK_FACE = [0.5, 0.25] as const;

export interface PortraitFrame {
  faceX: number;
  faceY: number;
  scale: number;
  height: number;
}

export interface PortraitRect {
  left: number;
  top: number;
  width: number;
  height: number;
}

export const portraitRect = (
  godId: string,
  frame: PortraitFrame
): PortraitRect => {
  const [artW, artH] = GOD_DIM[godId] ?? FALLBACK_DIM;
  const [faceX, faceY] = GOD_FACE[godId] ?? FALLBACK_FACE;
  const reachesBottom = (frame.height - frame.faceY) / ((1 - faceY) * artH);
  const scale = Math.max(frame.scale, reachesBottom);
  const width = Math.round(artW * scale);
  const height = Math.round(artH * scale);
  return {
    left: Math.round(frame.faceX - faceX * width),
    top: Math.round(frame.faceY - faceY * height),
    width,
    height,
  };
};
