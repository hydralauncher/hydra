import { Avatar } from "@renderer/components";
import { ProfileGamificationPills } from "../profile-hero/profile-gamification-pills";
import { useProfileAccent } from "../profile-showcase/use-profile-accent";

interface EditProfilePreviewProps {
  name: string;
  bio: string;
  photo: string | null;
  banner: string | null;
  userId: string | undefined;
}

export function EditProfilePreview({
  name,
  bio,
  photo,
  banner,
  userId,
}: Readonly<EditProfilePreviewProps>) {
  const [accent] = useProfileAccent(userId);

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
          <ProfileGamificationPills showCoins={false} accent={accent} />
        </div>
      </div>
    </div>
  );
}
