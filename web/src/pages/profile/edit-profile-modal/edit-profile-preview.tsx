import { Avatar } from "@renderer/components";
import { ProfileGamificationPills } from "../profile-hero/profile-gamification-pills";

interface EditProfilePreviewProps {
  name: string;
  bio: string;
  photo: string | null;
  banner: string | null;
}

export function EditProfilePreview({
  name,
  bio,
  photo,
  banner,
}: Readonly<EditProfilePreviewProps>) {
  return (
    <div className="edit-profile-preview">
      {banner && (
        <img className="edit-profile-preview__banner" src={banner} alt="" />
      )}
      <div className="edit-profile-preview__body">
        <Avatar size={72} src={photo} alt={name} />
        <div className="edit-profile-preview__text">
          <b>{name}</b>
          {bio && <p>{bio}</p>}
          <ProfileGamificationPills showCoins={false} />
        </div>
      </div>
    </div>
  );
}
