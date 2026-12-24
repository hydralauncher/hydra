import type { PointerEvent as ReactPointerEvent, SyntheticEvent } from "react";
import { isPeeled, peelHover, peelMove, peelWarm } from "./sticker-peel";

type PeelEvent = ReactPointerEvent<Element>;

let held: Element | null = null;

const letGo = () => {
  held = null;
};

export const warmOnLoad = (event: SyntheticEvent<HTMLImageElement>) =>
  peelWarm(event.currentTarget);

export function peelPointer(isEditing: boolean, stickerSelector?: string) {
  const stickerOf = ({ currentTarget }: PeelEvent) =>
    stickerSelector
      ? currentTarget.querySelector(stickerSelector)
      : currentTarget;
  const isPressing = (event: PeelEvent) => isEditing && event.buttons !== 0;

  return {
    onPointerEnter: (event: PeelEvent) => {
      const sticker = stickerOf(event);
      if (sticker && (!isPressing(event) || held === sticker)) {
        peelHover(sticker, true, event);
      }
    },
    onPointerMove: (event: PeelEvent) => {
      const sticker = stickerOf(event);
      if (sticker && !isPressing(event)) peelMove(sticker, event);
    },
    onPointerDown: isEditing
      ? (event: PeelEvent) => {
          const sticker = stickerOf(event);
          if (!sticker || !isPeeled(sticker)) return;
          held = sticker;
          window.addEventListener("pointerdown", letGo, {
            capture: true,
            once: true,
          });
        }
      : undefined,
    onPointerLeave: (event: PeelEvent) => {
      const sticker = stickerOf(event);
      if (sticker) peelHover(sticker, false);
    },
  };
}
