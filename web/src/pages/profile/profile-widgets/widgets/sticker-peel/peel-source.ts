import { alphaHull, type Point } from "./peel-gl";

const PEEL_PADDING = 0.18;
const MAX_TEXTURE_SIZE = 1024;
const HULL_SAMPLES = 64;
const HULL_MIN_ROWS = 8;
const HULL_ALPHA_CUTOFF = 127;
const RING_OVERLAP = 1;
const MAX_SOURCES = 48;
const FALLBACK_FRAME_MS = 100;
const MICROSECONDS_PER_MS = 1000;

type Frame = VideoFrame | ImageBitmap;

export interface PeelSource {
  canvas: HTMLCanvasElement;
  meshX: number;
  meshY: number;
  hull: Point[];
  version: number;
  animated: boolean;
  tick: (now: number) => void;
}

export interface StickerEdge {
  corner: number;
  ring: number;
  ringColor: string;
}

const sources = new Map<string, Promise<PeelSource | null>>();
const ready = new Map<string, PeelSource>();

async function fetchBlob(url: string) {
  try {
    const response = await fetch(url, { mode: "cors" });
    if (response.ok) return await response.blob();
  } catch {
    const response = await fetch(url, { mode: "cors", cache: "reload" });
    if (response.ok) return await response.blob();
  }
  return null;
}

async function openAnimation(blob: Blob) {
  if (typeof ImageDecoder === "undefined") return null;
  if (!(await ImageDecoder.isTypeSupported(blob.type))) return null;
  const decoder = new ImageDecoder({
    data: await blob.arrayBuffer(),
    type: blob.type,
  });
  await decoder.tracks.ready;
  const track = decoder.tracks.selectedTrack;
  if (track?.animated && track.frameCount > 1) {
    return { decoder, count: track.frameCount };
  }
  decoder.close();
  return null;
}

const frameWidth = (frame: Frame) =>
  "displayWidth" in frame ? frame.displayWidth : frame.width;
const frameHeight = (frame: Frame) =>
  "displayHeight" in frame ? frame.displayHeight : frame.height;
const frameDelay = (frame: Frame) =>
  "duration" in frame && frame.duration
    ? frame.duration / MICROSECONDS_PER_MS
    : FALLBACK_FRAME_MS;

async function buildSource(
  url: string,
  edge: StickerEdge
): Promise<PeelSource | null> {
  const blob = await fetchBlob(url);
  if (!blob) return null;
  const animation = await openAnimation(blob).catch(() => null);
  const first: Frame = animation
    ? (await animation.decoder.decode({ frameIndex: 0 })).image
    : await createImageBitmap(blob);
  const iw = frameWidth(first);
  const ih = frameHeight(first);
  const fit = Math.min(
    1,
    MAX_TEXTURE_SIZE / (Math.max(iw, ih) * (1 + 2 * PEEL_PADDING))
  );
  const w0 = Math.max(1, Math.round(iw * fit));
  const h0 = Math.max(1, Math.round(ih * fit));
  const px = Math.round(w0 * PEEL_PADDING);
  const py = Math.round(h0 * PEEL_PADDING);
  const canvas = document.createElement("canvas");
  canvas.width = w0 + px * 2;
  canvas.height = h0 + py * 2;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context) {
    first.close();
    animation?.decoder.close();
    return null;
  }
  const side = Math.min(w0, h0);
  const radius = edge.corner * side;
  const ring = edge.ring * side;
  const paintRing = () => {
    context.strokeStyle = edge.ringColor;
    context.lineWidth = ring + RING_OVERLAP;
    context.beginPath();
    context.roundRect(
      px - ring / 2,
      py - ring / 2,
      w0 + ring,
      h0 + ring,
      radius + ring / 2
    );
    context.stroke();
  };
  const paint = (frame: Frame) => {
    context.clearRect(0, 0, canvas.width, canvas.height);
    context.save();
    if (radius > 0) {
      context.beginPath();
      context.roundRect(px, py, w0, h0, radius);
      context.clip();
    }
    context.drawImage(frame, px, py, w0, h0);
    context.restore();
    if (ring > 0) paintRing();
  };
  paint(first);
  const hull = alphaHull(
    first,
    ih / iw,
    HULL_SAMPLES,
    HULL_MIN_ROWS,
    HULL_ALPHA_CUTOFF
  );
  let index = 0;
  let due = performance.now() + frameDelay(first);
  let isDecoding = false;
  first.close();

  const source: PeelSource = {
    canvas,
    meshX: canvas.width / w0,
    meshY: canvas.height / h0,
    hull,
    version: 0,
    animated: Boolean(animation),
    tick: (now) => {
      if (!animation || isDecoding || now < due) return;
      isDecoding = true;
      const next = (index + 1) % animation.count;
      animation.decoder
        .decode({ frameIndex: next })
        .then(({ image }) => {
          paint(image);
          due = performance.now() + frameDelay(image);
          image.close();
          index = next;
          source.version++;
          isDecoding = false;
        })
        .catch(() => {
          source.animated = false;
        });
    },
  };
  return source;
}

const sourceKey = (url: string, { corner, ring, ringColor }: StickerEdge) =>
  [corner, ring, ringColor, url].join("|");

function forgetOldest() {
  for (const key of sources.keys()) {
    if (sources.size <= MAX_SOURCES) return;
    sources.delete(key);
    ready.delete(key);
  }
}

export function loadPeelSource(url: string, edge: StickerEdge) {
  const key = sourceKey(url, edge);
  const known = sources.get(key);
  if (known) {
    sources.delete(key);
    sources.set(key, known);
    return known;
  }
  const source = buildSource(url, edge)
    .catch(() => null)
    .then((built) => {
      if (sources.get(key) !== source) return built;
      if (built) ready.set(key, built);
      else sources.delete(key);
      return built;
    });
  sources.set(key, source);
  forgetOldest();
  return source;
}

export const readyPeelSource = (url: string, edge: StickerEdge) =>
  ready.get(sourceKey(url, edge));
