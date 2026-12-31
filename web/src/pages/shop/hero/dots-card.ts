import { getWidgetPreviewUrl } from "@renderer/pages/profile/profile-widgets/registry/widget-previews";
import type { ShopFrameItem, ShopItem } from "../catalogue/shop-model";

export const CELL = 6;
export const CARD_WIDTH = 300;
export const CARD_HEIGHT = 178;
export const COLUMNS_PER_CARD = CARD_WIDTH / CELL;
export const ROWS_PER_CARD = Math.ceil(CARD_HEIGHT / CELL);

const LUMA = { red: 0.2126, green: 0.7152, blue: 0.0722 };
const BYTES_PER_PIXEL = 4;
const BASE_DENSITY = 2;
const AVATAR_SIZE = 110;
const FRAME_SIZE = 153;
const AVATAR_RADIUS = 4;
const BACKGROUND = { middle: "#2b2c31", edge: "#17171a", reach: 0.6 };
const PLACEHOLDER = { background: "#1f1f1f", person: "#8e919b" };
const PATTERN = { color: "rgba(255, 255, 255, 0.06)", gap: 8, radius: 0.8 };

const ASSET_TIMEOUT_MS = 10_000;

type Paint = (context: CanvasRenderingContext2D) => void;

export interface DotsCard {
  paint: Paint;
  video: HTMLVideoElement | null;
  brightness: Uint8ClampedArray;
  readBrightness: () => void;
}

const withDeadline = <T>(task: Promise<T>, release: () => void) =>
  new Promise<T>((resolve, reject) => {
    const timer = setTimeout(() => {
      release();
      reject(new Error("The asset took too long to load"));
    }, ASSET_TIMEOUT_MS);
    task.then(resolve, reject).finally(() => clearTimeout(timer));
  });

const releaseVideo = (video: HTMLVideoElement) => {
  video.pause();
  video.removeAttribute("src");
  video.load();
};

const loadImage = async (url: string) => {
  const image = new Image();
  image.crossOrigin = "anonymous";
  image.src = url;
  await withDeadline(image.decode(), () => image.removeAttribute("src"));
  return image;
};

const loadVideo = (url: string) => {
  const video = document.createElement("video");
  video.crossOrigin = "anonymous";
  video.muted = true;
  video.loop = true;
  video.playsInline = true;
  const task = new Promise<HTMLVideoElement>((resolve, reject) => {
    video.addEventListener("loadeddata", () => resolve(video), { once: true });
    video.addEventListener("error", () => reject(new Error(url)), {
      once: true,
    });
    video.src = url;
    video.load();
  });
  return withDeadline(task, () => releaseVideo(video));
};

const paintPlaceholder = (
  context: CanvasRenderingContext2D,
  left: number,
  top: number
) => {
  const middle = left + AVATAR_SIZE / 2;
  context.fillStyle = PLACEHOLDER.background;
  context.fillRect(left, top, AVATAR_SIZE, AVATAR_SIZE);
  context.fillStyle = PLACEHOLDER.person;
  context.beginPath();
  context.arc(
    middle,
    top + AVATAR_SIZE * 0.38,
    AVATAR_SIZE * 0.17,
    0,
    Math.PI * 2
  );
  context.arc(middle, top + AVATAR_SIZE * 0.92, AVATAR_SIZE * 0.3, Math.PI, 0);
  context.fill();
};

const createFrameBase = (avatar: HTMLImageElement | null) => {
  const canvas = document.createElement("canvas");
  canvas.width = CARD_WIDTH * BASE_DENSITY;
  canvas.height = CARD_HEIGHT * BASE_DENSITY;
  const context = canvas.getContext("2d");
  if (!context) return canvas;
  context.scale(BASE_DENSITY, BASE_DENSITY);
  const light = context.createRadialGradient(
    CARD_WIDTH / 2,
    CARD_HEIGHT / 2,
    0,
    CARD_WIDTH / 2,
    CARD_HEIGHT / 2,
    CARD_WIDTH * BACKGROUND.reach
  );
  light.addColorStop(0, BACKGROUND.middle);
  light.addColorStop(1, BACKGROUND.edge);
  context.fillStyle = light;
  context.fillRect(0, 0, CARD_WIDTH, CARD_HEIGHT);
  context.fillStyle = PATTERN.color;
  for (let y = PATTERN.gap / 2; y < CARD_HEIGHT; y += PATTERN.gap) {
    for (let x = PATTERN.gap / 2; x < CARD_WIDTH; x += PATTERN.gap) {
      context.beginPath();
      context.arc(x, y, PATTERN.radius, 0, Math.PI * 2);
      context.fill();
    }
  }
  const left = (CARD_WIDTH - AVATAR_SIZE) / 2;
  const top = (CARD_HEIGHT - AVATAR_SIZE) / 2;
  context.beginPath();
  context.roundRect(left, top, AVATAR_SIZE, AVATAR_SIZE, AVATAR_RADIUS);
  context.clip();
  if (avatar) {
    const side = Math.min(avatar.naturalWidth, avatar.naturalHeight);
    context.drawImage(
      avatar,
      (avatar.naturalWidth - side) / 2,
      (avatar.naturalHeight - side) / 2,
      side,
      side,
      left,
      top,
      AVATAR_SIZE,
      AVATAR_SIZE
    );
  } else {
    paintPlaceholder(context, left, top);
  }
  return canvas;
};

const createCard = (paint: Paint, video: HTMLVideoElement | null): DotsCard => {
  const canvas = document.createElement("canvas");
  canvas.width = COLUMNS_PER_CARD;
  canvas.height = ROWS_PER_CARD;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  context?.scale(1 / CELL, 1 / CELL);
  const brightness = new Uint8ClampedArray(COLUMNS_PER_CARD * ROWS_PER_CARD);
  const readBrightness = () => {
    if (!context) return;
    paint(context);
    const { data } = context.getImageData(
      0,
      0,
      COLUMNS_PER_CARD,
      ROWS_PER_CARD
    );
    for (let index = 0; index < brightness.length; index += 1) {
      const pixel = index * BYTES_PER_PIXEL;
      brightness[index] =
        data[pixel] * LUMA.red +
        data[pixel + 1] * LUMA.green +
        data[pixel + 2] * LUMA.blue;
    }
  };
  readBrightness();
  return { paint, video, brightness, readBrightness };
};

const loadFrameCard = async (
  { frame }: ShopFrameItem,
  avatar: HTMLImageElement | null
) => {
  const video =
    frame.assetType === "VIDEO" ? await loadVideo(frame.assetUrl) : null;
  const art = video ?? (await loadImage(frame.assetUrl));
  const base = createFrameBase(avatar);
  return createCard((context) => {
    context.drawImage(base, 0, 0, CARD_WIDTH, CARD_HEIGHT);
    context.drawImage(
      art,
      (CARD_WIDTH - FRAME_SIZE) / 2,
      (CARD_HEIGHT - FRAME_SIZE) / 2,
      FRAME_SIZE,
      FRAME_SIZE
    );
  }, video);
};

const loadWidgetCard = async (url: string) => {
  const image = await loadImage(url);
  const shownHeight = (image.naturalWidth * CARD_HEIGHT) / CARD_WIDTH;
  return createCard(
    (context) =>
      context.drawImage(
        image,
        0,
        0,
        image.naturalWidth,
        Math.min(image.naturalHeight, shownHeight),
        0,
        0,
        CARD_WIDTH,
        CARD_HEIGHT
      ),
    null
  );
};

export async function loadDotsCards(
  items: readonly ShopItem[],
  avatarUrl: string | null
): Promise<DotsCard[]> {
  const hasFrames = items.some(({ kind }) => kind === "frame");
  const avatar =
    hasFrames && avatarUrl
      ? await loadImage(avatarUrl).catch(() => null)
      : null;
  const results = await Promise.allSettled(
    items.map(async (item) => {
      if (item.kind === "frame") return loadFrameCard(item, avatar);
      const url = getWidgetPreviewUrl(item.widget, item.game);
      return url ? loadWidgetCard(url) : null;
    })
  );
  return results.flatMap((result) =>
    result.status === "fulfilled" && result.value ? [result.value] : []
  );
}

export const releaseDotsCards = (cards: readonly DotsCard[]) => {
  for (const { video } of cards) {
    if (video) releaseVideo(video);
  }
};
