import type { TFunction } from "i18next";

/** The desktop app's limits, checked after cropping and before the upload. */
export const PROFILE_IMAGE_MAX_BYTES = {
  avatar: 10 * 1024 * 1024,
  banner: 20 * 1024 * 1024,
} as const;

export const PROFILE_IMAGE_MAX_SIDE = 16_384;

export type ProfileImageVariant = keyof typeof PROFILE_IMAGE_MAX_BYTES;

const REJECTED_IMAGE_ERRORS = new Set([
  "image-too-large",
  "image-dimensions-too-large",
  "image-unsupported",
  "active-subscription-required",
  "higher-tier-required",
]);

/** An image the user must replace or a plan they lack: not a failure. */
export const isRejectedProfileImage = (error: unknown) =>
  error instanceof Error && REJECTED_IMAGE_ERRORS.has(error.message);

/** Turns an upload failure into the desktop app's specific `user_profile.*` messages. */
export const getProfileImageErrorMessage = (
  error: unknown,
  variant: ProfileImageVariant,
  t: TFunction
) => {
  const message = error instanceof Error ? error.message : "";
  const status = (error as { status?: number | null } | null)?.status ?? null;

  if (message === "image-too-large") {
    return t(
      variant === "avatar"
        ? "image_too_large_avatar"
        : "image_too_large_banner",
      { size: PROFILE_IMAGE_MAX_BYTES[variant] / (1024 * 1024) }
    );
  }
  if (message === "image-dimensions-too-large") {
    return t("image_dimensions_too_large", { size: PROFILE_IMAGE_MAX_SIDE });
  }
  if (message === "image-unsupported") return t("image_unsupported");
  if (
    message === "active-subscription-required" ||
    message === "higher-tier-required"
  ) {
    return t("image_subscription_required");
  }
  const uploadStatus = /^image-upload-failed-(\d+)$/.exec(message)?.[1];
  if (uploadStatus) return t("image_server_rejected", { status: uploadStatus });
  if (status) return t("image_server_rejected", { status });
  return t("image_network_failure");
};
