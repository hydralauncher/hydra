import type { CSSProperties } from "react";
import cn from "classnames";
import { Avatar } from "@renderer/components";
import {
  getShownMode,
  type ProfileBackgroundSettings,
} from "../profile-background/profile-background";
import { ProfileGamificationPills } from "../profile-hero/profile-gamification-pills";
import { ShowcaseFlame } from "../profile-showcase/showcase-flame";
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
  const mode = getShownMode(background.mode, Boolean(banner));
  const shownBanner = mode === "NONE" ? null : banner;

  return (
    <div
      className={cn(
        "edit-profile-preview",
        `edit-profile-preview--${mode.toLowerCase()}`
      )}
      style={
        {
          "--background-dim": background.dim / 100,
          "--background-blur": `${background.blur * PREVIEW_BLUR_PX}px`,
        } as CSSProperties
      }
    >
      {shownBanner && (
        <div className="edit-profile-preview__banner">
          <img src={shownBanner} alt="" />
        </div>
      )}
      <div className="edit-profile-preview__body">
        <Avatar size={88} src={photo} alt={name} />
        <div className="edit-profile-preview__text">
          <b>{name}</b>
          {bio && <p>{bio}</p>}
          <ProfileGamificationPills
            showCoins={false}
            accent={accent}
            flameIcon={ShowcaseFlame}
            hideEmptyStreak
          />
        </div>
      </div>
    </div>
  );
}
