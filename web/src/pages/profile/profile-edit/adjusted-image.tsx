import type { CSSProperties } from "react";
import type { CropVariant } from "../profile-image-crop-modal/profile-image-crop-modal";
import { cropStyle } from "../profile-widgets/widgets/shots-settings-model";
import { frameRatio, type DraftImage } from "./image-adjust";
import "./adjusted-image.scss";

interface AdjustedImageProps {
  image: DraftImage;
  variant: CropVariant;
}

export function AdjustedImage({
  image,
  variant,
}: Readonly<AdjustedImageProps>) {
  return (
    <div className="adjusted-image">
      <div
        className="adjusted-image__frame"
        data-adjust-frame={variant === "avatar" ? "avatar" : "banner"}
        style={{ "--frame-ratio": frameRatio(variant) } as CSSProperties}
      >
        <img
          src={image.path}
          alt=""
          draggable={false}
          style={cropStyle(image.adjust)}
        />
      </div>
    </div>
  );
}
