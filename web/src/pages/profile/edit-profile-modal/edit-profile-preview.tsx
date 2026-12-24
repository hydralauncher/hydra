import type { CSSProperties } from "react";
import cn from "classnames";
import { Avatar } from "@renderer/components";
import type { ProfileBackgroundSettings } from "../profile-background/profile-background";
import { ProfileGamificationPills } from "../profile-hero/profile-gamification-pills";
import { useProfileAccent } from "../profile-showcase/use-profile-accent";

// The page blurs up to 28px across the window; the preview is much smaller.
const PREVIEW_BLUR_PX = 0.12;

interface EditProfilePreviewProps {
  name: string;
  bio: string;
  photo: string | null;
  banner: string | null;
  background: ProfileBackgroundSettings;
  userId: string | undefined;
}

export function EditProfilePreview({
  name,
  bio,
  photo,
  banner,
  background,
  userId,
}: Readonly<EditProfilePreviewProps>) {
  const [accent] = useProfileAccent(userId);
  const isFullPage = background.mode === "PAGE" && Boolean(banner);

  return (
    <div
      className={cn("edit-profile-preview", {
        "edit-profile-preview--full-page": isFullPage,
      })}
      style={
        {
          "--background-dim": background.dim / 100,
          "--background-blur": `${background.blur * PREVIEW_BLUR_PX}px`,
        } as CSSProperties
      }
    >
      {banner && (
        <img className="edit-profile-preview__banner" src={banner} alt="" />
      )}
      <div className="edit-profile-preview__body">
        <Avatar size={72} src={photo} alt={name} />
        <div className="edit-profile-preview__text">
          <b>{name}</b>
          {bio && <p>{bio}</p>}
          <ProfileGamificationPills showCoins={false} accent={accent} />
        </div>
      </div>
      {isFullPage && (
        <div className="edit-profile-preview__widgets" aria-hidden="true">
          <i />
          <i />
          <i />
        </div>
      )}
    </div>
  );
}
