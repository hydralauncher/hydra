import { useLayoutEffect, useState } from "react";
import { createPortal } from "react-dom";
import type { DraftImage } from "../profile-edit/image-adjust";
import type { ProfileBackgroundSettings } from "./profile-background";
import {
  ProfileBackgroundImage,
  backgroundStyle,
} from "./profile-background-image";
import "./profile-page-background.scss";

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
      style={backgroundStyle(settings)}
      aria-hidden="true"
    >
      <div className="profile-page-background__view">
        <ProfileBackgroundImage
          src={src}
          adjustable={adjustable}
          variant="page"
        />
      </div>
    </div>,
    host
  );
}
