import { useState } from "react";
import { useTranslation } from "react-i18next";
import { PlusIcon } from "@primer/octicons-react";
import { useToast, useUserDetails } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import {
  getProfileImageMetadata,
  getProfileImageSize,
} from "../profile-image-metadata";
import { ProfileImageCropModal } from "../profile-image-crop-modal/profile-image-crop-modal";
import { CloudTag } from "../profile-widgets/settings/setting-controls";
import type { ProfileBackgroundSettings } from "../profile-background/profile-background";
import { EditProfileBackgroundSettings } from "./edit-profile-background-settings";
import { EditProfileBannerLock } from "./edit-profile-banner-lock";
import { EditProfileGameTile } from "./edit-profile-game-tile";
import {
  PHOTO_MIN_SIDE,
  PIXEL_AVATAR_SIZE,
  buildPixelAvatarUrl,
} from "./edit-profile-model";
import { EditProfileTile } from "./edit-profile-tile";
import { useRandomArtGames } from "./use-random-art-games";
import "./edit-profile-media.scss";

export type MediaValue = string | null | undefined;
type MediaKind = "avatar" | "banner";

interface EditProfileMediaProps {
  photo: MediaValue;
  banner: MediaValue;
  currentPhoto: string | null;
  currentBanner: string | null;
  background: ProfileBackgroundSettings;
  onPhotoChange: (value: string | null) => void;
  onBannerChange: (value: string | null) => void;
  onBackgroundChange: (value: ProfileBackgroundSettings) => void;
}

const IMAGE_FILTERS = [
  {
    name: "Image",
    extensions: ["jpg", "jpeg", "png", "apng", "gif", "webp"],
  },
];

export function EditProfileMedia({
  photo,
  banner,
  currentPhoto,
  currentBanner,
  background,
  onPhotoChange,
  onBannerChange,
  onBackgroundChange,
}: Readonly<EditProfileMediaProps>) {
  const { t } = useTranslation("user_profile");
  const { hasActiveSubscription, userDetails } = useUserDetails();
  const { showErrorToast } = useToast();
  const { photoGames, bannerGames } = useRandomArtGames();
  const [tab, setTab] = useState<MediaKind>("avatar");
  const [crop, setCrop] = useState<{
    path: string;
    isAnimated: boolean;
  } | null>(null);
  // The picked image before its crop: the two modes crop to different shapes.
  const [bannerSource, setBannerSource] = useState<typeof crop>(null);

  const isAvatar = tab === "avatar";
  const isLocked = !isAvatar && !hasActiveSubscription;
  const value = isAvatar ? photo : banner;
  const shown =
    value === undefined ? (isAvatar ? currentPhoto : currentBanner) : value;
  const apply = isAvatar ? onPhotoChange : onBannerChange;

  const prepare = async (path: string) => {
    const metadata = await getProfileImageMetadata(path);
    if (!metadata.isAnimated || !isAvatar || hasActiveSubscription) {
      setCrop({ path, isAnimated: metadata.isAnimated });
      return;
    }
    const { imagePath } = await bridge
      .processProfileImage(path)
      .catch((error) => {
        logger.error("Failed to process profile image", error);
        showErrorToast(t("image_process_failure"));
        return { imagePath: null };
      });
    if (imagePath) setCrop({ path: imagePath, isAnimated: false });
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
    await prepare(filePaths[0]);
  };

  const handleBackgroundChange = (next: ProfileBackgroundSettings) => {
    onBackgroundChange(next);
    if (next.mode !== background.mode && banner && bannerSource) {
      setCrop(bannerSource);
    }
  };

  const pixelUrl = userDetails?.id ? buildPixelAvatarUrl(userDetails.id) : null;

  const pickPixel = async () => {
    if (!pixelUrl) return;
    try {
      await prepare(
        await bridge.pickRasterizedImage(pixelUrl, PIXEL_AVATAR_SIZE)
      );
    } catch (error) {
      logger.error("Failed to load pixel avatar", error);
      showErrorToast(t("image_process_failure"));
    }
  };

  const pickGameArt = async (url: string) => {
    try {
      await prepare(await bridge.pickImageFromUrl(url));
    } catch (error) {
      logger.error("Failed to load game artwork", error);
      showErrorToast(t("image_process_failure"));
    }
  };

  return (
    <div className="edit-profile-media">
      <div className="edit-profile-media__tabs" role="tablist">
        {(["avatar", "banner"] as const).map((kind) => (
          <button
            key={kind}
            type="button"
            role="tab"
            aria-selected={tab === kind}
            onClick={() => setTab(kind)}
          >
            {t(
              kind === "avatar"
                ? "edit_profile_tab_avatar"
                : "edit_profile_tab_background"
            )}
            {kind === "banner" && !hasActiveSubscription && (
              <CloudTag label={t("widget_cloud_tag")} />
            )}
          </button>
        ))}
      </div>
      {isLocked ? (
        <EditProfileBannerLock />
      ) : (
        <>
          {!isAvatar && (
            <EditProfileBackgroundSettings
              value={background}
              image={shown}
              onChange={handleBackgroundChange}
            />
          )}
          <p className="edit-profile-media__hint">
            {t(
              !isAvatar && background.mode === "PAGE"
                ? "edit_profile_page_hint"
                : `edit_profile_${tab}_hint`
            )}
          </p>
          <div className="edit-profile-media__grid">
            <EditProfileTile
              label={t(`edit_profile_upload_${tab}`)}
              sub={t(`edit_profile_upload_${tab}_sub`)}
              isOn={false}
              isWide={!isAvatar}
              onClick={() => void upload()}
            >
              <PlusIcon size={20} />
            </EditProfileTile>
            {shown && (
              <EditProfileTile
                label={t(value ? "edit_profile_new" : "edit_profile_current")}
                sub={t(`edit_profile_tab_${tab}`)}
                isOn
                isWide={!isAvatar}
                onClick={() => {
                  if (value !== undefined) apply(shown);
                }}
              >
                <img src={shown} alt="" />
              </EditProfileTile>
            )}
            {isAvatar ? (
              pixelUrl && (
                <EditProfileTile
                  label={t("edit_profile_pixel")}
                  sub={t("edit_profile_pixel_sub")}
                  isOn={false}
                  isWide={false}
                  onClick={() => void pickPixel()}
                >
                  <img src={pixelUrl} alt="" />
                </EditProfileTile>
              )
            ) : (
              <EditProfileTile
                label={t("edit_profile_default")}
                sub={t("edit_profile_default_banner")}
                isOn={!shown}
                isWide
                onClick={() => apply(null)}
              />
            )}
            {(isAvatar ? photoGames : bannerGames).map((game) => (
              <EditProfileGameTile
                key={`${tab}-${game.shop}-${game.objectId}`}
                game={game}
                kind={isAvatar ? "icons" : "heroes"}
                onPick={(url) => void pickGameArt(url)}
              />
            ))}
          </div>
        </>
      )}
      <ProfileImageCropModal
        visible={Boolean(crop)}
        imagePath={crop?.path ?? null}
        variant={!isAvatar && background.mode === "PAGE" ? "page" : tab}
        isAnimated={crop?.isAnimated ?? false}
        onClose={() => setCrop(null)}
        onApply={(path) => {
          apply(path);
          if (!isAvatar) setBannerSource(crop);
          setCrop(null);
        }}
      />
    </div>
  );
}
