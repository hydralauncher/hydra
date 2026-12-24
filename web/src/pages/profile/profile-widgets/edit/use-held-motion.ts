import { useLayoutEffect, type RefObject } from "react";
import type { TrayVariant } from "../canvas/use-selection";

const HELD_FRAMES = 3;

export function useHeldMotion(
  ref: RefObject<HTMLElement | null>,
  variant: TrayVariant
) {
  useLayoutEffect(() => {
    const tray = ref.current;
    if (!tray?.getAnimations) return;
    const views = tray.querySelectorAll(":scope > .edit-tray__view");
    const motions = [tray, ...views]
      .flatMap((element) => element.getAnimations())
      .filter((motion) => motion instanceof CSSAnimation);
    if (motions.length === 0) return;
    for (const motion of motions) motion.pause();
    let left = HELD_FRAMES;
    const wait = () => {
      left -= 1;
      if (left > 0) {
        frame = requestAnimationFrame(wait);
        return;
      }
      for (const motion of motions) {
        if (motion.playState === "paused") motion.play();
      }
    };
    let frame = requestAnimationFrame(wait);
    return () => cancelAnimationFrame(frame);
  }, [ref, variant]);
}
