import { useContext } from "react";
import { useTranslation } from "react-i18next";
import { CircleSlashIcon, UploadIcon } from "@primer/octicons-react";
import { userProfileContext } from "@renderer/context";
import { useProfileDraft } from "../profile-edit/profile-draft";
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
  const { draft, images, pickBanner } = useProfileDraft();
  const games = useGameBanners();

  const picked = draft.banner;
  const isUploadPicked = Boolean(picked && !picked.artUrl);
  const upload = isUploadPicked ? picked : draft.uploadedBanner;
  const saved = userProfile?.backgroundImageUrl ?? null;
  const current = upload?.path ?? saved;

  return (
    <>
      <div className="edit-profile-media__banners">
        <EditProfileTile
          label={t("edit_profile_upload_banner")}
          isOn={false}
          isWide
          onClick={onUpload}
        >
          <UploadIcon size={18} />
        </EditProfileTile>
        {current && (
          <EditProfileTile
            label={t("edit_profile_current")}
            isOn={picked === undefined || isUploadPicked}
            isWide
            onClick={() => pickBanner(upload ?? undefined)}
          >
            <img src={current} alt="" />
          </EditProfileTile>
        )}
        <EditProfileTile
          label={t("edit_profile_empty")}
          isOn={!images.banner}
          isWide
          onClick={() => pickBanner(saved ? null : undefined)}
        >
          <CircleSlashIcon size={18} />
        </EditProfileTile>
      </div>
      {games?.length !== 0 && (
        <div className="edit-profile-media__banners">
          {games
            ? games.map(({ title, art }) => (
                <EditProfileTile
                  key={art.url}
                  label={title}
                  isOn={picked?.artUrl === art.url}
                  isWide
                  onClick={() => {
                    if (picked?.artUrl !== art.url) onPickArt(art.url);
                  }}
                >
                  <img src={art.thumb} alt="" />
                </EditProfileTile>
              ))
            : LOADING_TILES.map((at) => (
                <span
                  key={at}
                  className="edit-profile-media__tile-loading edit-profile-media__tile-loading--wide"
                />
              ))}
        </div>
      )}
    </>
  );
}
