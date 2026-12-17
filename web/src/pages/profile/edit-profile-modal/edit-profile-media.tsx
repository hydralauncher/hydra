import { useState } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import { CheckIcon, PlusIcon } from "@primer/octicons-react";
import { useToast, useUserDetails } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import { getProfileImageMetadata } from "../profile-image-metadata";
import { ProfileImageCropModal } from "../profile-image-crop-modal/profile-image-crop-modal";

export type MediaValue = string | null | undefined;
type MediaKind = "avatar" | "banner";

interface EditProfileMediaProps {
  photo: MediaValue;
  banner: MediaValue;
  currentPhoto: string | null;
  currentBanner: string | null;
  onPhotoChange: (value: string | null) => void;
  onBannerChange: (value: string | null) => void;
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
  onPhotoChange,
  onBannerChange,
}: Readonly<EditProfileMediaProps>) {
  const { t } = useTranslation("user_profile");
  const { hasActiveSubscription } = useUserDetails();
  const { showErrorToast } = useToast();
  const [tab, setTab] = useState<MediaKind>("avatar");
  const [crop, setCrop] = useState<{
    path: string;
    isAnimated: boolean;
  } | null>(null);

  const isAvatar = tab === "avatar";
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
    if (filePaths?.length) await prepare(filePaths[0]);
  };

  const tile = (
    key: string,
    label: string,
    sub: string,
    isOn: boolean,
    onClick: () => void,
    image?: string | null
  ) => (
    <button
      key={key}
      type="button"
      className={cn("edit-profile-media__tile", {
        "edit-profile-media__tile--on": isOn,
      })}
      aria-pressed={isOn}
      onClick={onClick}
    >
      <span
        className={cn("edit-profile-media__thumb", {
          "edit-profile-media__thumb--wide": !isAvatar,
        })}
      >
        {image ? (
          <img src={image} alt="" />
        ) : (
          key === "upload" && <PlusIcon size={20} />
        )}
      </span>
      <b>{label}</b>
      <span>{sub}</span>
      {isOn && (
        <em className="edit-profile-media__check">
          <CheckIcon size={12} />
        </em>
      )}
    </button>
  );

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
            {t(`edit_profile_tab_${kind}`)}
          </button>
        ))}
      </div>
      <p className="edit-profile-media__hint">
        {t(`edit_profile_${tab}_hint`)}
      </p>
      <div className="edit-profile-media__grid">
        {tile(
          "upload",
          t("edit_profile_upload"),
          t("edit_profile_upload_sub"),
          false,
          () => void upload()
        )}
        {shown &&
          tile(
            "current",
            t(value ? "edit_profile_new" : "edit_profile_current"),
            t(`edit_profile_tab_${tab}`),
            true,
            () => apply(shown),
            shown
          )}
        {tile(
          "default",
          t("edit_profile_default"),
          t(`edit_profile_default_${tab}`),
          !shown,
          () => apply(null)
        )}
      </div>
      <ProfileImageCropModal
        visible={Boolean(crop)}
        imagePath={crop?.path ?? null}
        variant={tab}
        isAnimated={crop?.isAnimated ?? false}
        onClose={() => setCrop(null)}
        onApply={(path) => {
          apply(path);
          setCrop(null);
        }}
      />
    </div>
  );
}
