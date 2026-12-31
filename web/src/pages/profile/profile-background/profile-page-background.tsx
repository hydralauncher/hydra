import { useLayoutEffect, useState, type CSSProperties } from "react";
import { createPortal } from "react-dom";
import { AdjustedImage } from "../profile-edit/adjusted-image";
import type { DraftImage } from "../profile-edit/image-adjust";
import {
  BACKGROUND_BLUR_MAX,
  type ProfileBackgroundSettings,
} from "./profile-background";
import "./profile-page-background.scss";

const MAX_BLUR_PX = 28;

const findHost = () => document.querySelector<HTMLElement>(".profile__wrapper");

interface ProfilePageBackgroundProps {
  src: string;
  adjustable: DraftImage | null;
  settings: ProfileBackgroundSettings;
}

/** The profile's image behind the profile area, never the header or sidebar. */
export function ProfilePageBackground({
  src,
  adjustable,
  settings,
}: Readonly<ProfilePageBackgroundProps>) {
  const [host, setHost] = useState(findHost);

  useLayoutEffect(() => setHost(findHost()), []);

  if (!host) return null;

  return createPortal(
    <div
      className="profile-page-background"
      style={
        {
          "--background-dim": settings.dim / 100,
          "--background-blur": `${(settings.blur / BACKGROUND_BLUR_MAX) * MAX_BLUR_PX}px`,
        } as CSSProperties
      }
      aria-hidden="true"
    >
      <div className="profile-page-background__view">
        <div className="profile-page-background__image">
          {adjustable ? (
            <AdjustedImage image={adjustable} variant="page" />
          ) : (
            <img src={src} alt="" />
          )}
        </div>
      </div>
    </div>,
    host
  );
}
