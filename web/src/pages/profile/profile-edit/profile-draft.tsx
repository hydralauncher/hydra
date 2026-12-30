import {
  createContext,
  useCallback,
  useContext,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import { useTranslation } from "react-i18next";
import { userProfileContext } from "@renderer/context";
import { useToast, useUserDetails } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import type { UpdateProfileRequest } from "@types";
import {
  getBackgroundSettings,
  getShownMode,
  isSameBackground,
  type ProfileBackgroundSettings,
} from "../profile-background/profile-background";
import {
  NAME_MAX,
  NAME_MIN,
  flattenBio,
} from "../edit-profile-modal/edit-profile-model";
import type { ShotCrop } from "../profile-widgets/widgets/shots-settings-model";
import {
  bannerVariant,
  renderDraftImage,
  type DraftImage,
} from "./image-adjust";
import {
  getProfileImageErrorMessage,
  isRejectedProfileImage,
} from "../profile-image-errors";

export type MediaKind = "avatar" | "banner";

interface ProfileDraft {
  name?: string;
  bio?: string;
  avatar?: DraftImage | null;
  banner?: DraftImage | null;
  background?: ProfileBackgroundSettings;
}

interface ProfileDraftContextValue {
  draft: ProfileDraft;
  name: string;
  bio: string;
  images: Record<MediaKind, string | null>;
  adjustable: Record<MediaKind, DraftImage | null>;
  background: ProfileBackgroundSettings;
  nameError: string | null;
  isSaving: boolean;
  isDirty: boolean;
  openMedia: MediaKind | null;
  setOpenMedia: (kind: MediaKind | null) => void;
  adjust: (kind: MediaKind, adjust: ShotCrop) => void;
  change: (patch: ProfileDraft) => void;
  discard: () => void;
  save: () => Promise<boolean>;
}

const adjustableOf = (image: DraftImage | null | undefined) =>
  image && !image.isAnimated ? image : null;

const DraftContext = createContext<ProfileDraftContextValue | null>(null);

export function ProfileDraftProvider({
  children,
}: Readonly<{ children: ReactNode }>) {
  const { t } = useTranslation("user_profile");
  const { userProfile, getUserProfile } = useContext(userProfileContext);
  const { fetchUserDetails, patchUser } = useUserDetails();
  const { showErrorToast } = useToast();
  const [draft, setDraft] = useState<ProfileDraft>({});
  const [isSaving, setIsSaving] = useState(false);
  const [openMedia, setOpenMedia] = useState<MediaKind | null>(null);

  const savedName = userProfile?.displayName ?? "";
  const savedBio = flattenBio(userProfile?.bio ?? "");
  const savedBackground = useMemo(
    () => getBackgroundSettings(userProfile),
    [userProfile]
  );
  const name = draft.name ?? savedName;
  const bio = draft.bio ?? savedBio;
  const background = draft.background ?? savedBackground;

  const nameLength = name.trim().length;
  let nameError: string | null = null;
  if (name !== savedName) {
    if (nameLength === 0) nameError = t("required_field");
    else if (nameLength < NAME_MIN) nameError = t("displayname_min_length");
    else if (nameLength > NAME_MAX) {
      nameError = t("edit_profile_name_max_length", { max: NAME_MAX });
    }
  }

  const change = useCallback(
    (patch: ProfileDraft) => setDraft((current) => ({ ...current, ...patch })),
    []
  );
  const adjust = useCallback(
    (kind: MediaKind, next: ShotCrop) =>
      setDraft((current) => {
        const image = current[kind];
        return image
          ? { ...current, [kind]: { ...image, adjust: next } }
          : current;
      }),
    []
  );
  const discard = useCallback(() => {
    setDraft({});
    setOpenMedia(null);
  }, []);

  const save = async () => {
    if (isSaving) return false;
    if (nameError) {
      showErrorToast(nameError);
      return false;
    }
    const { avatar, banner } = draft;
    const patch: UpdateProfileRequest = {
      ...(name !== savedName && { displayName: name.trim() }),
      ...(bio !== savedBio && { bio: bio.trim() }),
      ...(!isSameBackground(background, savedBackground) && {
        backgroundMode: background.mode,
        backgroundDim: background.dim,
        backgroundBlur: background.blur,
        backgroundPanel: background.hasPanel,
      }),
    };
    if (
      Object.keys(patch).length === 0 &&
      avatar === undefined &&
      banner === undefined
    ) {
      return true;
    }

    setIsSaving(true);
    try {
      if (avatar !== undefined) {
        patch.profileImageUrl =
          avatar && (await renderDraftImage(avatar, "avatar"));
      }
      if (banner !== undefined) {
        patch.backgroundImageUrl =
          banner &&
          (await renderDraftImage(banner, bannerVariant(background.mode)));
      }
      await patchUser(patch);
      await Promise.allSettled([fetchUserDetails(), getUserProfile()]);
      discard();
      return true;
    } catch (error) {
      if (!isRejectedProfileImage(error)) {
        logger.error("Failed to save profile", error);
      }
      const image = avatar ? "avatar" : banner ? "banner" : null;
      showErrorToast(
        image ? getProfileImageErrorMessage(error, image, t) : t("try_again")
      );
      return false;
    } finally {
      setIsSaving(false);
    }
  };

  const value: ProfileDraftContextValue = {
    draft,
    name,
    bio,
    images: {
      avatar:
        draft.avatar === undefined
          ? (userProfile?.profileImageUrl ?? null)
          : (draft.avatar?.path ?? null),
      banner:
        draft.banner === undefined
          ? (userProfile?.backgroundImageUrl ?? null)
          : (draft.banner?.path ?? null),
    },
    adjustable: {
      avatar: adjustableOf(draft.avatar),
      banner: adjustableOf(draft.banner),
    },
    background,
    nameError,
    isSaving,
    isDirty:
      name !== savedName ||
      bio !== savedBio ||
      draft.avatar !== undefined ||
      draft.banner !== undefined ||
      !isSameBackground(background, savedBackground),
    openMedia,
    setOpenMedia,
    adjust,
    change,
    discard,
    save,
  };

  return (
    <DraftContext.Provider value={value}>{children}</DraftContext.Provider>
  );
}

export function useProfileDraft() {
  const value = useContext(DraftContext);
  if (!value) throw new Error("useProfileDraft needs a ProfileDraftProvider");
  return value;
}

export function useProfileBackground() {
  const { draft, background, adjustable } = useProfileDraft();
  const { backgroundImage } = useContext(userProfileContext);
  const image =
    (draft.banner === undefined ? backgroundImage : draft.banner?.path) || null;

  return {
    settings: background,
    image,
    adjustable: adjustable.banner,
    mode: getShownMode(background.mode, Boolean(image)),
  };
}
