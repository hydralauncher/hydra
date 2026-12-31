import { useTranslation } from "react-i18next";
import { PersonIcon, UploadIcon } from "@primer/octicons-react";
import { useUserDetails } from "@renderer/hooks";
import { useProfileDraft } from "../profile-edit/profile-draft";
import { useRecentPhotos } from "../profile-edit/use-recent-photos";
import { buildPixelAvatarUrl } from "./edit-profile-model";
import { EditProfileTile } from "./edit-profile-tile";

const RECENT_PHOTOS = 3;
const LOADING_TILES = Array.from({ length: RECENT_PHOTOS }, (_, at) => at);

interface EditProfilePhotosProps {
  onUpload: () => void;
  onPickPixel: (url: string) => void;
}

export function EditProfilePhotos({
  onUpload,
  onPickPixel,
}: Readonly<EditProfilePhotosProps>) {
  const { t } = useTranslation("user_profile");
  const { userDetails } = useUserDetails();
  const { draft, images, pickAvatar } = useProfileDraft();
  const recent = useRecentPhotos(true);
  const pixelUrl = userDetails?.id ? buildPixelAvatarUrl(userDetails.id) : null;

  const picked = draft.avatar;
  const isUntouched = picked === undefined;
  const isUploadPicked = Boolean(picked && !picked.origin);
  const upload = isUploadPicked ? picked : draft.uploadedAvatar;
  const isPixelSaved =
    Boolean(images.avatar) &&
    recent !== null &&
    !recent.some((photo) => photo.isCurrent);
  const isPixelOn = isUntouched ? isPixelSaved : picked?.origin === "pixel";
  const shownRecent = recent?.slice(0, RECENT_PHOTOS - (upload ? 1 : 0));

  return (
    <div className="edit-profile-media__photos">
      <EditProfileTile
        label={t("edit_profile_upload_avatar")}
        isOn={false}
        onClick={onUpload}
      >
        <UploadIcon size={18} />
      </EditProfileTile>
      {pixelUrl && (
        <EditProfileTile
          label={t("edit_profile_pixel")}
          isOn={isPixelOn}
          onClick={() =>
            isPixelSaved ? pickAvatar(undefined) : onPickPixel(pixelUrl)
          }
        >
          <img src={pixelUrl} alt="" />
        </EditProfileTile>
      )}
      {upload && (
        <EditProfileTile
          label={t("edit_profile_new")}
          isOn={isUploadPicked}
          onClick={() => pickAvatar(upload)}
        >
          <img src={upload.path} alt="" />
        </EditProfileTile>
      )}
      {shownRecent
        ? shownRecent.map(({ url, isCurrent }) => (
            <EditProfileTile
              key={url}
              label={t(
                isCurrent ? "edit_profile_current" : "edit_profile_recent"
              )}
              isOn={
                isUntouched
                  ? isCurrent
                  : picked?.origin === "recent" && picked.path === url
              }
              onClick={() =>
                pickAvatar(
                  isCurrent ? undefined : { path: url, origin: "recent" }
                )
              }
            >
              <img src={url} alt="" />
            </EditProfileTile>
          ))
        : LOADING_TILES.map((at) => (
            <span key={at} className="edit-profile-media__tile-loading" />
          ))}
      <EditProfileTile
        label={t("edit_profile_no_photo")}
        isOn={!images.avatar}
        onClick={() =>
          pickAvatar(isUntouched && !images.avatar ? undefined : null)
        }
      >
        <PersonIcon size={24} />
      </EditProfileTile>
    </div>
  );
}
