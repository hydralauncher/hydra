import { useContext, useEffect, useRef, useState } from "react";
import { useForm } from "react-hook-form";
import { useTranslation } from "react-i18next";
import { yupResolver } from "@hookform/resolvers/yup";
import * as yup from "yup";
import { Button, Modal, ModalProps, TextField } from "@renderer/components";
import { userProfileContext } from "@renderer/context";
import { useToast, useUserDetails } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import type { UpdateProfileRequest } from "@types";
import {
  getProfileImageErrorMessage,
  isRejectedProfileImage,
} from "../profile-image-errors";
import { useSetBackgroundDraft } from "../profile-background/background-draft";
import {
  getBackgroundSettings,
  isSameBackground,
  type ProfileBackgroundSettings,
} from "../profile-background/profile-background";
import {
  EditProfileMedia,
  type MediaKind,
  type MediaValue,
} from "./edit-profile-media";
import { BIO_MAX, NAME_MAX, NAME_MIN, flattenBio } from "./edit-profile-model";
import { EditProfilePreview } from "./edit-profile-preview";
import "./edit-profile-modal.scss";

interface FormValues {
  displayName: string;
  bio: string;
}

export function EditProfileModal(
  props: Omit<ModalProps, "children" | "title">
) {
  const { t } = useTranslation("user_profile");
  const { userProfile, getUserProfile } = useContext(userProfileContext);
  const { userDetails, fetchUserDetails, patchUser } = useUserDetails();
  const { showSuccessToast, showErrorToast } = useToast();
  const [photo, setPhoto] = useState<MediaValue>(undefined);
  const [banner, setBanner] = useState<MediaValue>(undefined);
  const [tab, setTab] = useState<MediaKind>("avatar");
  const setBackgroundDraft = useSetBackgroundDraft();
  const [newBackground, setNewBackground] =
    useState<ProfileBackgroundSettings | null>(null);

  const schema = yup.object({
    displayName: yup
      .string()
      .required(t("required_field"))
      .min(NAME_MIN, t("displayname_min_length"))
      .test(
        "displayname-max",
        t("edit_profile_name_max_length", { max: NAME_MAX }),
        (value) =>
          value === userDetails?.displayName || (value?.length ?? 0) <= NAME_MAX
      ),
    bio: yup.string().max(BIO_MAX).defined(),
  });

  const {
    register,
    reset,
    watch,
    handleSubmit,
    formState: { isSubmitting, isDirty, dirtyFields, errors },
  } = useForm<FormValues>({
    resolver: yupResolver(schema),
    defaultValues: { displayName: "", bio: "" },
  });

  const wasVisibleRef = useRef(false);
  useEffect(() => {
    const opened = props.visible && !wasVisibleRef.current;
    wasVisibleRef.current = props.visible;
    if (!opened) return;
    reset({
      displayName: userDetails?.displayName ?? "",
      bio: flattenBio(userProfile?.bio ?? ""),
    });
    setPhoto(undefined);
    setBanner(undefined);
    setNewBackground(null);
    setTab("avatar");
  }, [props.visible, reset, userDetails?.displayName, userProfile?.bio]);

  const currentPhoto = userDetails?.profileImageUrl ?? null;
  const currentBanner = userProfile?.backgroundImageUrl ?? null;
  const name = watch("displayName");
  const bio = watch("bio");
  const currentBackground = getBackgroundSettings(userProfile);
  const background = newBackground ?? currentBackground;
  const hasNewBackground = !isSameBackground(background, currentBackground);
  const hasChanges =
    isDirty || photo !== undefined || banner !== undefined || hasNewBackground;
  const canSave = !isSubmitting && hasChanges;
  const bioField = register("bio");

  const isBackgroundEdited = banner !== undefined || newBackground !== null;
  const draftImage = banner === undefined ? currentBanner : banner;
  useEffect(() => {
    if (!props.visible || !isBackgroundEdited) return undefined;
    setBackgroundDraft({ settings: background, image: draftImage });
    return () => setBackgroundDraft(null);
  }, [
    props.visible,
    isBackgroundEdited,
    newBackground,
    draftImage,
    setBackgroundDraft,
  ]);

  const onSubmit = async (values: FormValues) => {
    const patch: UpdateProfileRequest = {
      displayName: values.displayName,
      ...(dirtyFields.bio && { bio: flattenBio(values.bio).trim() }),
      ...(photo !== undefined && { profileImageUrl: photo }),
      ...(banner !== undefined && { backgroundImageUrl: banner }),
      ...(hasNewBackground && {
        backgroundMode: background.mode,
        backgroundDim: background.dim,
        backgroundBlur: background.blur,
        backgroundPanel: background.hasPanel,
      }),
    };
    try {
      await patchUser(patch);
      await Promise.allSettled([fetchUserDetails(), getUserProfile()]);
      props.onClose();
      showSuccessToast(t("profile_saved"));
    } catch (error) {
      if (!isRejectedProfileImage(error)) {
        logger.error("Failed to save profile", error);
      }
      const image = photo ? "avatar" : banner ? "banner" : null;
      showErrorToast(
        image ? getProfileImageErrorMessage(error, image, t) : t("try_again")
      );
    }
  };

  return (
    <Modal
      {...props}
      title={t("edit_profile")}
      description={t("edit_profile_subtitle")}
      clickOutsideToClose={false}
      noContentPadding
      className="edit-profile-modal"
    >
      <form
        onSubmit={handleSubmit(onSubmit)}
        className="edit-profile-modal__form"
      >
        <EditProfilePreview
          name={name || userDetails?.displayName || ""}
          bio={bio}
          photo={photo === undefined ? currentPhoto : photo}
          banner={banner === undefined ? currentBanner : banner}
          background={background}
          userId={userProfile?.id}
        />

        <div className="edit-profile-modal__body">
          <TextField
            {...register("displayName")}
            label={t("display_name")}
            minLength={NAME_MIN}
            maxLength={NAME_MAX}
            containerProps={{ style: { width: "100%" } }}
            error={errors.displayName?.message}
          />

          <label className="edit-profile-modal__bio">
            <span className="edit-profile-modal__label">
              {t("edit_profile_bio")}
              <em>
                {bio.length} / {BIO_MAX}
              </em>
            </span>
            <textarea
              {...bioField}
              onChange={(event) => {
                event.target.value = flattenBio(event.target.value);
                return bioField.onChange(event);
              }}
              rows={3}
              maxLength={BIO_MAX}
              placeholder={t("edit_profile_bio_placeholder")}
            />
          </label>

          <EditProfileMedia
            tab={tab}
            onTabChange={setTab}
            photo={photo}
            banner={banner}
            currentPhoto={currentPhoto}
            currentBanner={currentBanner}
            background={background}
            onBackgroundChange={setNewBackground}
            onPhotoChange={setPhoto}
            onBannerChange={setBanner}
          />
        </div>

        <div className="edit-profile-modal__footer">
          {hasChanges && (
            <span className="edit-profile-modal__dirty">
              {t("unsaved_changes")}
            </span>
          )}
          <Button theme="outline" onClick={props.onClose}>
            {t("cancel")}
          </Button>
          <Button type="submit" disabled={!canSave}>
            {isSubmitting ? t("saving") : t("edit_profile_save")}
          </Button>
        </div>
      </form>
    </Modal>
  );
}
