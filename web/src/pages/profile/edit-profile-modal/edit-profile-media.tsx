import { useTranslation } from "react-i18next";
import { PlusIcon } from "@primer/octicons-react";
import { useToast, useUserDetails } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import {
  getProfileImageMetadata,
  getProfileImageSize,
} from "../profile-image-metadata";
import { centered } from "../profile-edit/image-adjust";
import { useProfileDraft, type MediaKind } from "../profile-edit/profile-draft";
import { TrayPanel } from "../profile-widgets/edit/tray-panel";
import {
  EditProfileBackgroundOptions,
  EditProfileLayouts,
} from "./edit-profile-background-settings";
import { EditProfileBannerLock } from "./edit-profile-banner-lock";
import { EditProfileGameTile } from "./edit-profile-game-tile";
import { PHOTO_MIN_SIDE, PIXEL_AVATAR_SIZE } from "./edit-profile-model";
import { EditProfilePhotos } from "./edit-profile-photos";
import { EditProfileTile } from "./edit-profile-tile";
import { useRandomArtGames } from "./use-random-art-games";
import "./edit-profile-media.scss";

const IMAGE_FILTERS = [
  {
    name: "Image",
    extensions: ["jpg", "jpeg", "png", "apng", "gif", "webp"],
  },
];

export function EditProfileMedia({ kind }: Readonly<{ kind: MediaKind }>) {
  const { t } = useTranslation("user_profile");
  const { hasActiveSubscription } = useUserDetails();
  const { showErrorToast } = useToast();
  const {
    draft,
    images,
    background,
    isSaving,
    change,
    pickAvatar,
    prepare,
    setOpenMedia,
  } = useProfileDraft();
  const isAvatar = kind === "avatar";
  const artGames = useRandomArtGames(!isAvatar);
  const hasImages = isAvatar || background.mode !== "NONE";
  const isLocked = !isAvatar && !hasActiveSubscription;
  const picked = draft[kind];
  const isAnimatedPick = picked && "isAnimated" in picked && picked.isAnimated;
  const shown = images[kind];

  const place = async (path: string, isAnimated: boolean, origin?: "pixel") => {
    const size = await getProfileImageSize(path);
    if (!size) {
      showErrorToast(t("image_unsupported"));
      return;
    }
    const image = { path, ...size, isAnimated, adjust: centered() };
    if (!isAvatar) change({ banner: image });
    else if (origin) pickAvatar({ ...image, origin });
    else change({ avatar: image, uploadedAvatar: undefined });
  };

  const placeAllowed = async (path: string) => {
    const metadata = await getProfileImageMetadata(path);
    if (!metadata.isAnimated || !isAvatar || hasActiveSubscription) {
      await place(path, metadata.isAnimated);
      return;
    }
    const { imagePath } = await bridge.processProfileImage(path);
    await place(imagePath, false);
  };

  const upload = async () => {
    const { filePaths } = await bridge.showOpenDialog({
      properties: ["openFile"],
      filters: IMAGE_FILTERS,
    });
    if (!filePaths?.length) return;
    if (isAvatar) {
      const size = await getProfileImageSize(filePaths[0]);
      if (size && Math.min(size.width, size.height) < PHOTO_MIN_SIDE) {
        showErrorToast(t("image_too_small_avatar", { size: PHOTO_MIN_SIDE }));
        return;
      }
    }
    try {
      await prepare(placeAllowed(filePaths[0]));
    } catch (error) {
      logger.error("Failed to prepare image", error);
      showErrorToast(t("image_process_failure"));
    }
  };

  const pickPixel = async (pixelUrl: string) => {
    try {
      await prepare(
        bridge
          .pickRasterizedImage(pixelUrl, PIXEL_AVATAR_SIZE)
          .then((path) => place(path, false, "pixel"))
      );
    } catch (error) {
      logger.error("Failed to load pixel avatar", error);
      showErrorToast(t("image_process_failure"));
    }
  };

  const pickGameArt = async (url: string) => {
    try {
      await prepare(bridge.pickImageFromUrl(url).then(placeAllowed));
    } catch (error) {
      logger.error("Failed to load game artwork", error);
      showErrorToast(t("image_process_failure"));
    }
  };

  return (
    <TrayPanel
      title={t(`edit_profile_tab_${kind}`)}
      onClose={() => setOpenMedia(null)}
    >
      <fieldset className="edit-profile-media" disabled={isSaving}>
        {isLocked ? (
          <EditProfileBannerLock />
        ) : (
          <>
            {!isAvatar && (
              <>
                <b className="edit-profile-media__heading">
                  {t("edit_profile_layout")}
                </b>
                <EditProfileLayouts
                  value={background}
                  image={shown}
                  onChange={(next) => change({ background: next })}
                />
                <p className="edit-profile-media__hint">
                  {t("edit_profile_layout_hint")}
                </p>
              </>
            )}
            {hasImages && (
              <>
                <b className="edit-profile-media__heading">
                  {t(
                    isAvatar ? "edit_profile_tab_avatar" : "edit_profile_image"
                  )}
                </b>
                {isAvatar && (
                  <EditProfilePhotos
                    onUpload={() => void upload()}
                    onPickPixel={(url) => void pickPixel(url)}
                  />
                )}
                <p className="edit-profile-media__hint">
                  {t(
                    isAvatar && hasActiveSubscription
                      ? "edit_profile_avatar_hint_cloud"
                      : `edit_profile_${kind}_hint`
                  )}
                </p>
                {isAnimatedPick && (
                  <p className="edit-profile-media__hint">
                    {t("edit_profile_animated_hint")}
                  </p>
                )}
                {!isAvatar && (
                  <div className="edit-profile-media__grid">
                    <EditProfileTile
                      label={t("edit_profile_upload_banner")}
                      sub={t("edit_profile_upload_banner_sub")}
                      isOn={false}
                      isWide
                      onClick={() => void upload()}
                    >
                      <PlusIcon size={20} />
                    </EditProfileTile>
                    {shown && (
                      <EditProfileTile
                        label={t(
                          picked ? "edit_profile_new" : "edit_profile_current"
                        )}
                        sub={t("edit_profile_tab_banner")}
                        isOn
                        isWide
                      >
                        <img src={shown} alt="" />
                      </EditProfileTile>
                    )}
                    <EditProfileTile
                      label={t("edit_profile_default")}
                      sub={t("edit_profile_default_banner")}
                      isOn={!shown}
                      isWide
                      onClick={() => change({ banner: null })}
                    />
                    {artGames.map((game) => (
                      <EditProfileGameTile
                        key={`${game.shop}-${game.objectId}`}
                        game={game}
                        onPick={(url) => void pickGameArt(url)}
                      />
                    ))}
                  </div>
                )}
              </>
            )}
            {!isAvatar && (
              <EditProfileBackgroundOptions
                value={background}
                hasImage={Boolean(shown)}
                onChange={(next) => change({ background: next })}
              />
            )}
          </>
        )}
      </fieldset>
    </TrayPanel>
  );
}
