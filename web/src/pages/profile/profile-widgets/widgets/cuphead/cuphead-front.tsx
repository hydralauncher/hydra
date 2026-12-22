import { useEffect, useRef, type CSSProperties, type ReactNode } from "react";
import cn from "classnames";
import type { GameArt } from "../slot-game/game-art";
import {
  BLUE_FRAME,
  drawFrame,
  loadImage,
  quilt,
  useBoxSize,
  type Area,
} from "./cuphead-sheet";

type Box = readonly [number, number, number, number];

interface Cutout {
  box: Box;
  erase: readonly Box[];
}

interface Front {
  id: "card_cup" | "card_mug";
  size: readonly [number, number];
  paper: Box;
  character: Cutout;
  title: Cutout;
  ribbon: Readonly<Record<"left" | "middle" | "right", Box>>;
  disc: Box;
}

export const CUPHEAD_FRONTS: Readonly<Record<"cuphead" | "mugman", Front>> = {
  cuphead: {
    id: "card_cup",
    size: [585, 665],
    paper: [42, 405, 90, 42],
    character: {
      box: [104, 108, 502, 452],
      erase: [[462, 96, 520, 162]],
    },
    title: {
      box: [40, 40, 536, 156],
      erase: [
        [20, 122, 150, 180],
        [150, 106, 466, 180],
      ],
    },
    ribbon: {
      left: [20, 580, 54, 630],
      middle: [90, 580, 490, 630],
      right: [522, 580, 558, 630],
    },
    disc: [53, 458, 131, 536],
  },
  mugman: {
    id: "card_mug",
    size: [585, 663],
    paper: [42, 405, 90, 42],
    character: {
      box: [54, 106, 500, 448],
      erase: [
        [40, 90, 196, 122],
        [444, 90, 520, 172],
      ],
    },
    title: {
      box: [40, 38, 536, 154],
      erase: [
        [20, 118, 150, 180],
        [150, 101, 462, 180],
      ],
    },
    ribbon: {
      left: [20, 579, 54, 629],
      middle: [90, 579, 490, 629],
      right: [522, 579, 558, 629],
    },
    disc: [53, 456, 131, 534],
  },
};

export const cropStyle = (
  art: GameArt,
  front: Front,
  [x0, y0, x1, y1]: Box
): CSSProperties => {
  const [width, height] = front.size;
  const w = x1 - x0;
  const h = y1 - y0;
  return {
    backgroundImage: `url("${art.src(front.id) ?? ""}")`,
    backgroundSize: `${(width / w) * 100}% ${(height / h) * 100}%`,
    backgroundPosition: `${(x0 / (width - w)) * 100}% ${(y0 / (height - h)) * 100}%`,
  };
};

const FEATHER = 18;

function featheredCrop(
  image: CanvasImageSource,
  { box: [x0, y0, x1, y1], erase }: Cutout,
  bottom: number
) {
  const width = x1 - x0;
  const height = y1 - y0;
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext("2d");
  if (!context) return canvas;
  context.drawImage(image, x0, y0, width, height, 0, 0, width, height);
  context.globalCompositeOperation = "destination-out";
  context.filter = `blur(${FEATHER / 3}px)`;
  for (const [left, top, right, end] of erase) {
    context.fillRect(left - x0, top - y0, right - left, end - top);
  }
  const edge = FEATHER / 2;
  context.fillRect(-width, -height, width + edge, height * 3);
  context.fillRect(width - edge, -height, width, height * 3);
  context.fillRect(-width, -height, width * 3, height + edge);
  if (bottom) context.fillRect(-width, height - bottom, width * 3, height);
  return canvas;
}

export interface FrontMetrics {
  width: number;
  height: number;
}

export interface FrontExtras {
  character?: Area;
  title?: Area;
}

interface FrontSheetProps {
  art: GameArt;
  front: Front;
  plan: (metrics: FrontMetrics) => FrontExtras;
  className?: string;
  children: (metrics: FrontMetrics) => ReactNode;
}

const FRAME_MARGIN = 6;
const FRAME_WIDTH = 9;
export const FRONT_EDGE = FRAME_MARGIN + FRAME_WIDTH;
const BEIGE: Box = [150, 150, 450, 450];

function paint(
  canvas: HTMLCanvasElement,
  image: HTMLImageElement,
  frame: CanvasImageSource | null,
  front: Front,
  metrics: FrontMetrics,
  extras: FrontExtras
) {
  const ratio = window.devicePixelRatio || 1;
  canvas.width = Math.round(metrics.width * ratio);
  canvas.height = Math.round(metrics.height * ratio);
  const context = canvas.getContext("2d");
  if (!context) return;
  context.imageSmoothingQuality = "high";
  const paperFill = (source: CanvasImageSource, box: Box, area: Area) => {
    const [x0, y0, x1, y1] = box;
    context.drawImage(
      source,
      x0,
      y0,
      x1 - x0,
      y1 - y0,
      area.left,
      area.top,
      area.width,
      area.height
    );
    quilt(context, source, area, ratio * 1.6, (_, random) => [
      x0 + random() * (x1 - x0 - 20),
      y0 + random() * (y1 - y0 - 30),
      20,
    ]);
  };
  const inset = (by: number) => ({
    left: by * ratio,
    top: by * ratio,
    width: canvas.width - by * ratio * 2,
    height: canvas.height - by * ratio * 2,
  });
  const [x, y, w, h] = front.paper;
  if (frame) paperFill(frame, BEIGE, inset(0));
  paperFill(image, [x, y, x + w, y + h], inset(FRAME_MARGIN));
  if (frame) {
    drawFrame(
      context,
      frame,
      BLUE_FRAME,
      inset(FRAME_MARGIN),
      FRAME_WIDTH * ratio
    );
  }

  const clip = inset(FRONT_EDGE);
  context.save();
  context.beginPath();
  context.rect(clip.left, clip.top, clip.width, clip.height);
  context.clip();
  const place = (area: Area) =>
    [
      area.left * ratio,
      area.top * ratio,
      area.width * ratio,
      area.height * ratio,
    ] as const;
  if (extras.character) {
    context.drawImage(
      featheredCrop(image, front.character, 0),
      ...place(extras.character)
    );
  }
  if (extras.title) {
    context.drawImage(
      featheredCrop(image, front.title, FEATHER / 2),
      ...place(extras.title)
    );
  }
  context.restore();
}

export function CupFront({
  art,
  front,
  plan,
  className,
  children,
}: Readonly<FrontSheetProps>) {
  const [ref, size] = useBoxSize();
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const src = art.src(front.id);
  const frameSrc = art.src(BLUE_FRAME.id);
  const ready = size.width > 0 && size.height > 0;

  useEffect(() => {
    if (!src || !size.width || !size.height) return;
    let cancelled = false;
    Promise.all([
      loadImage(src),
      frameSrc ? loadImage(frameSrc).catch(() => null) : null,
    ])
      .then(([image, frame]) => {
        const canvas = canvasRef.current;
        if (cancelled || !canvas) return;
        paint(canvas, image, frame, front, size, plan(size));
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [src, frameSrc, front, plan, size]);

  return (
    <div
      ref={ref}
      className={cn("cup-sheet", { "cup-sheet--bare": !src }, className)}
    >
      <canvas ref={canvasRef} aria-hidden="true" />
      {ready && children(size)}
    </div>
  );
}
