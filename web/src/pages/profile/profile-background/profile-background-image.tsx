import type { CSSProperties } from "react";
import { AdjustedImage } from "../profile-edit/adjusted-image";
import type { DraftImage } from "../profile-edit/image-adjust";
import type { CropVariant } from "../profile-image-crop-modal/profile-image-crop-modal";
import {
  BACKGROUND_BLUR_MAX,
  type ProfileBackgroundSettings,
} from "./profile-background";
import "./profile-background-image.scss";

const MAX_BLUR_PX = 28;

export const backgroundStyle = ({ dim, blur }: ProfileBackgroundSettings) =>
  ({
    "--background-dim": dim / 100,
    "--background-blur": `${(blur / BACKGROUND_BLUR_MAX) * MAX_BLUR_PX}px`,
  }) as CSSProperties;

interface ProfileBackgroundImageProps {
  src: string;
  adjustable: DraftImage | null;
  variant: CropVariant;
}

export function ProfileBackgroundImage({
  src,
  adjustable,
  variant,
}: Readonly<ProfileBackgroundImageProps>) {
  return (
    <div className="profile-background-image">
      {adjustable ? (
        <AdjustedImage image={adjustable} variant={variant} />
      ) : (
        <img src={src} alt="" />
      )}
    </div>
  );
}
