import { useContext } from "react";
import { useTranslation } from "react-i18next";
import { CircleSlashIcon, UploadIcon } from "@primer/octicons-react";
import { userProfileContext } from "@renderer/context";
import { useProfileDraft } from "../profile-edit/profile-draft";
import { ArtMedia } from "../profile-widgets/widgets/art-media";
import { EditProfileTile } from "./edit-profile-tile";
import { GAME_BANNERS, useGameBanners } from "./use-game-banners";

const LOADING_TILES = Array.from({ length: GAME_BANNERS }, (_, at) => at);

interface EditProfileBannersProps {
  onUpload: () => void;
  onPickArt: (url: string) => void;
}

export function EditProfileBanners({
  onUpload,
  onPickArt,
}: Readonly<EditProfileBannersProps>) {
  const { t } = useTranslation("user_profile");
  const { userProfile } = useContext(userProfileContext);
  const { draft, background, pickBanner, hideBanner } = useProfileDraft();
  const games = useGameBanners();

  const picked = draft.banner;
  const isHidden = background.mode === "NONE";
  const isUploadPicked = Boolean(picked && !picked.artUrl);
  const upload = isUploadPicked ? picked : draft.uploadedBanner;
  const saved = userProfile?.backgroundImageUrl ?? null;
  const current = upload?.path ?? saved;

  return (
    <>
      <div className="edit-profile-media__cards">
        <EditProfileTile
          label={t("edit_profile_upload_banner")}
          isOn={false}
          hasName
          onClick={onUpload}
        >
          <UploadIcon size={18} />
        </EditProfileTile>
        {current && (
          <EditProfileTile
            label={t("edit_profile_current")}
            isOn={!isHidden && (picked === undefined || isUploadPicked)}
            hasName
            onClick={() => pickBanner(upload)}
          >
            <img src={current} alt="" />
          </EditProfileTile>
        )}
        <EditProfileTile
          label={t("edit_profile_empty")}
          isOn={isHidden}
          hasName
          onClick={hideBanner}
        >
          <CircleSlashIcon size={18} />
        </EditProfileTile>
      </div>
      {games?.length !== 0 && (
        <div className="edit-profile-media__cards">
          {games
            ? games.map(({ title, art }) => (
                <EditProfileTile
                  key={art.url}
                  label={title}
                  isOn={!isHidden && picked?.artUrl === art.url}
                  hasName
                  onClick={() => {
                    if (picked?.artUrl === art.url) pickBanner(picked);
                    else onPickArt(art.url);
                  }}
                >
                  <ArtMedia src={art.thumb} />
                </EditProfileTile>
              ))
            : LOADING_TILES.map((at) => (
                <span
                  key={at}
                  className="edit-profile-media__tile-loading edit-profile-media__tile-loading--named"
                />
              ))}
        </div>
      )}
    </>
  );
}
