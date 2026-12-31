import {
  createContext,
  useCallback,
  useContext,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import { userProfileContext } from "@renderer/context";
import { useToast, useUserDetails } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import type { ProfileBackgroundMode, UpdateProfileRequest } from "@types";
import {
  getBackgroundSettings,
  getShownMode,
  isSameBackground,
  type ProfileBackgroundSettings,
} from "../profile-background/profile-background";
import {
  captureMode,
  playModeChange,
} from "../profile-background/mode-transition";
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

export type AvatarPick =
  (DraftImage & { origin?: "pixel" }) | { origin: "recent"; path: string };

export type BannerPick = DraftImage & { artUrl?: string };

interface ProfileDraft {
  name?: string;
  bio?: string;
  avatar?: AvatarPick | null;
  uploadedAvatar?: DraftImage;
  banner?: BannerPick;
  uploadedBanner?: DraftImage;
  background?: ProfileBackgroundSettings;
  hiddenMode?: ProfileBackgroundMode;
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
  pickAvatar: (next: AvatarPick | null | undefined) => void;
  pickBanner: (next: BannerPick | undefined) => void;
  hideBanner: () => void;
  discard: () => void;
  prepare: (task: Promise<void>) => Promise<void>;
  save: (saveWidgets: () => Promise<boolean>) => Promise<boolean>;
}

const adjustableOf = (image: AvatarPick | null | undefined) =>
  image && !("origin" in image && image.origin) && !image.isAnimated
    ? image
    : null;

const getNameError = (name: string, savedName: string, t: TFunction) => {
  if (name === savedName) return null;
  const { length } = name.trim();
  if (length === 0) return t("required_field");
  if (length < NAME_MIN) return t("displayname_min_length");
  if (length > NAME_MAX) {
    return t("edit_profile_name_max_length", { max: NAME_MAX });
  }
  return null;
};

const getShownImage = (
  image: AvatarPick | null | undefined,
  saved: string | null | undefined
) => (image === undefined ? saved : image?.path) ?? null;

const getRejectedKind = ({ avatar, banner }: ProfileDraft) => {
  if (avatar) return "avatar";
  return banner ? "banner" : null;
};

const buildProfilePatch = async (
  { name, bio, background, avatar, banner }: ProfileDraft,
  saved: { name: string; bio: string; background: ProfileBackgroundSettings }
) => {
  const patch: UpdateProfileRequest = {};
  if (name !== undefined && name !== saved.name) {
    patch.displayName = name.trim();
  }
  if (bio !== undefined && bio !== saved.bio) patch.bio = bio.trim();
  if (background && !isSameBackground(background, saved.background)) {
    patch.backgroundMode = background.mode;
    patch.backgroundDim = background.dim;
    patch.backgroundBlur = background.blur;
    patch.backgroundPanel = background.hasPanel;
  }
  if (avatar?.origin === "recent") {
    patch.recentProfileImageUrl = avatar.path;
  } else if (avatar !== undefined) {
    patch.profileImageUrl =
      avatar && (await renderDraftImage(avatar, "avatar"));
    if (avatar?.origin === "pixel") patch.isPixelAvatar = true;
  }
  if (banner !== undefined) {
    const { mode } = background ?? saved.background;
    patch.backgroundImageUrl = await renderDraftImage(
      banner,
      bannerVariant(mode)
    );
  }
  return patch;
};

const DraftContext = createContext<ProfileDraftContextValue | null>(null);

export function ProfileDraftProvider({
  children,
}: Readonly<{ children: ReactNode }>) {
  const { t } = useTranslation("user_profile");
  const { userProfile, getUserProfile } = useContext(userProfileContext);
  const { fetchUserDetails, patchUser } = useUserDetails();
  const { showErrorToast } = useToast();
  const [draft, setDraft] = useState<ProfileDraft>({});
  const draftRef = useRef(draft);
  const isSavingRef = useRef(false);
  const preparingRef = useRef<Promise<void>>(Promise.resolve());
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

  const nameError = getNameError(name, savedName, t);

  useLayoutEffect(playModeChange, [background.mode]);

  const update = useCallback(
    (next: ProfileDraft) => {
      const from = draftRef.current.background ?? savedBackground;
      const to = next.background ?? savedBackground;
      if (from.mode !== to.mode) captureMode();
      draftRef.current = next;
      setDraft(next);
    },
    [savedBackground]
  );
  const change = useCallback(
    (patch: ProfileDraft) => update({ ...draftRef.current, ...patch }),
    [update]
  );
  const pickAvatar = useCallback(
    (next: AvatarPick | null | undefined) => {
      const { avatar, uploadedAvatar } = draftRef.current;
      change({
        avatar: next,
        uploadedAvatar: avatar && !avatar.origin ? avatar : uploadedAvatar,
      });
    },
    [change]
  );
  const pickBanner = useCallback(
    (next: BannerPick | undefined) => {
      const { banner, uploadedBanner, hiddenMode } = draftRef.current;
      const settings = draftRef.current.background ?? savedBackground;
      const upload = [next, banner].find((image) => image && !image.artUrl);
      change({
        banner: next,
        uploadedBanner: upload ?? uploadedBanner,
        background:
          settings.mode === "NONE"
            ? { ...settings, mode: hiddenMode ?? "BANNER" }
            : settings,
      });
    },
    [change, savedBackground]
  );
  const hideBanner = useCallback(() => {
    const settings = draftRef.current.background ?? savedBackground;
    if (settings.mode === "NONE") return;
    change({
      background: { ...settings, mode: "NONE" },
      hiddenMode: settings.mode,
    });
  }, [change, savedBackground]);
  const adjust = useCallback(
    (kind: MediaKind, next: ShotCrop) => {
      const image = draftRef.current[kind];
      if (image && !isSavingRef.current) {
        change({ [kind]: { ...image, adjust: next } });
      }
    },
    [change]
  );
  const discard = useCallback(() => {
    update({});
    setOpenMedia(null);
  }, [update]);
  const prepare = useCallback((task: Promise<void>) => {
    preparingRef.current = Promise.allSettled([
      preparingRef.current,
      task,
    ]).then(() => undefined);
    return task;
  }, []);

  const saveProfile = useCallback(async () => {
    try {
      const patch = await buildProfilePatch(draftRef.current, {
        name: savedName,
        bio: savedBio,
        background: savedBackground,
      });
      if (Object.keys(patch).length === 0) return true;
      await patchUser(patch);
      await Promise.allSettled([fetchUserDetails(), getUserProfile()]);
      discard();
      return true;
    } catch (error) {
      if (!isRejectedProfileImage(error)) {
        logger.error("Failed to save profile", error);
      }
      const kind = getRejectedKind(draftRef.current);
      showErrorToast(
        kind ? getProfileImageErrorMessage(error, kind, t) : t("try_again")
      );
      return false;
    }
  }, [
    discard,
    fetchUserDetails,
    getUserProfile,
    patchUser,
    savedBackground,
    savedBio,
    savedName,
    showErrorToast,
    t,
  ]);

  const save = useCallback(
    async (saveWidgets: () => Promise<boolean>) => {
      if (isSavingRef.current) return false;
      if (nameError) {
        showErrorToast(nameError);
        return false;
      }
      isSavingRef.current = true;
      setIsSaving(true);
      try {
        await preparingRef.current;
        return (await saveProfile()) && (await saveWidgets());
      } finally {
        isSavingRef.current = false;
        setIsSaving(false);
      }
    },
    [nameError, saveProfile, showErrorToast]
  );

  const savedAvatarUrl = userProfile?.profileImageUrl;
  const savedBannerUrl = userProfile?.backgroundImageUrl;
  const value = useMemo<ProfileDraftContextValue>(
    () => ({
      draft,
      name,
      bio,
      images: {
        avatar: getShownImage(draft.avatar, savedAvatarUrl),
        banner: getShownImage(draft.banner, savedBannerUrl),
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
      pickAvatar,
      pickBanner,
      hideBanner,
      discard,
      prepare,
      save,
    }),
    [
      adjust,
      background,
      bio,
      change,
      discard,
      draft,
      hideBanner,
      isSaving,
      name,
      nameError,
      openMedia,
      pickAvatar,
      pickBanner,
      prepare,
      save,
      savedAvatarUrl,
      savedBackground,
      savedBannerUrl,
      savedBio,
      savedName,
    ]
  );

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
  const image = (draft.banner?.path ?? backgroundImage) || null;

  return {
    settings: background,
    image,
    adjustable: adjustable.banner,
    mode: getShownMode(background.mode, Boolean(image)),
  };
}
