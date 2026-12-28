import type { CSSProperties } from "react";
import { createPortal } from "react-dom";
import { BACKGROUND_BLUR_MAX } from "./profile-background";
import "./profile-page-background.scss";

const MAX_BLUR_PX = 28;

interface ProfilePageBackgroundProps {
  src: string;
  dim: number;
  blur: number;
}

/** The profile's image behind the whole window, header and sidebar included. */
export function ProfilePageBackground({
  src,
  dim,
  blur,
}: Readonly<ProfilePageBackgroundProps>) {
  return createPortal(
    <div
      className="profile-page-background"
      style={
        {
          "--background-dim": dim / 100,
          "--background-blur": `${(blur / BACKGROUND_BLUR_MAX) * MAX_BLUR_PX}px`,
        } as CSSProperties
      }
      aria-hidden="true"
    >
      <img src={src} alt="" />
    </div>,
    document.body
  );
}
