import type { ProfileBackgroundMode } from "@types";
import { bridge } from "@renderer/platform";
import {
  CROP_OUTPUT_SIZE,
  type CropVariant,
} from "../profile-image-crop-modal/profile-image-crop-modal";
import { blockTextSelection } from "../profile-widgets/canvas/block-text-selection";
import type { ShotCrop } from "../profile-widgets/widgets/shots-settings-model";

export const ZOOM_MIN = 1;
export const ZOOM_MAX = 2.5;
export const ZOOM_STEP = 0.05;
const CENTER = 50;
const MIN_ROOM = 2;

export interface DraftImage {
  path: string;
  width: number;
  height: number;
  isAnimated: boolean;
  adjust: ShotCrop;
}

export const centered = (): ShotCrop => ({ x: CENTER, y: CENTER, z: ZOOM_MIN });

export const frameRatio = (variant: CropVariant) =>
  CROP_OUTPUT_SIZE[variant].width / CROP_OUTPUT_SIZE[variant].height;

export const bannerVariant = (mode: ProfileBackgroundMode): CropVariant =>
  mode === "PAGE" ? "page" : "banner";

const clampPercent = (value: number) => Math.min(100, Math.max(0, value));

const moveBy = (
  { width, height, adjust }: DraftImage,
  frame: { width: number; height: number },
  dx: number,
  dy: number
): ShotCrop => {
  const ratio = width / height;
  const roomX =
    Math.max(frame.width, frame.height * ratio) * adjust.z - frame.width;
  const roomY =
    Math.max(frame.height, frame.width / ratio) * adjust.z - frame.height;
  return {
    ...adjust,
    x:
      roomX > MIN_ROOM ? clampPercent(adjust.x - (dx / roomX) * 100) : adjust.x,
    y:
      roomY > MIN_ROOM ? clampPercent(adjust.y - (dy / roomY) * 100) : adjust.y,
  };
};

const frameSize = (kind: "avatar" | "banner") =>
  document
    .querySelector(`[data-adjust-frame="${kind}"]`)
    ?.getBoundingClientRect();

export const nudgeImage = (
  kind: "avatar" | "banner",
  image: DraftImage,
  dx: number,
  dy: number
) => {
  const frame = frameSize(kind);
  return frame ? moveBy(image, frame, dx, dy) : image.adjust;
};

export const dragImage = (
  kind: "avatar" | "banner",
  image: DraftImage,
  start: { clientX: number; clientY: number },
  onChange: (adjust: ShotCrop) => void
) => {
  const frame = frameSize(kind);
  if (!frame) return;
  const allowSelection = blockTextSelection();
  const move = (event: PointerEvent) =>
    onChange(
      moveBy(
        image,
        frame,
        event.clientX - start.clientX,
        event.clientY - start.clientY
      )
    );
  const end = () => {
    allowSelection();
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", end);
    window.removeEventListener("pointercancel", end);
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", end);
  window.addEventListener("pointercancel", end);
};

export const renderDraftImage = async (
  { path, width, height, isAnimated, adjust }: DraftImage,
  variant: CropVariant
) => {
  if (isAnimated) return bridge.pickImageFromUrl(path);
  const output = CROP_OUTPUT_SIZE[variant];
  const ratio = output.width / output.height;
  const cropWidth = Math.min(width, height * ratio) / adjust.z;
  const cropHeight = cropWidth / ratio;
  const { imagePath } = await bridge.cropProfileImage(path, {
    left: ((width - cropWidth) * adjust.x) / 100,
    top: ((height - cropHeight) * adjust.y) / 100,
    width: cropWidth,
    height: cropHeight,
    outputWidth: output.width,
    outputHeight: output.height,
  });
  return imagePath;
};
