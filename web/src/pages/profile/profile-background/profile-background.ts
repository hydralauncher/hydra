import type { ProfileBackgroundMode, UserProfile } from "@types";

export const BACKGROUND_DIM_MIN = 30;
export const BACKGROUND_DIM_MAX = 90;
export const BACKGROUND_BLUR_MAX = 100;
const BACKGROUND_DIM_DEFAULT = 50;

export interface ProfileBackgroundSettings {
  mode: ProfileBackgroundMode;
  dim: number;
  blur: number;
  hasPanel: boolean;
}

/** An API without these fields leaves every profile on the banner. */
export const getBackgroundSettings = (
  profile: UserProfile | null
): ProfileBackgroundSettings => ({
  mode: profile?.backgroundMode ?? "BANNER",
  dim: Math.min(
    BACKGROUND_DIM_MAX,
    Math.max(
      BACKGROUND_DIM_MIN,
      profile?.backgroundDim ?? BACKGROUND_DIM_DEFAULT
    )
  ),
  blur: profile?.backgroundBlur ?? 0,
  hasPanel: profile?.backgroundPanel ?? false,
});

export const isSameBackground = (
  a: ProfileBackgroundSettings,
  b: ProfileBackgroundSettings
) =>
  (Object.keys(a) as (keyof ProfileBackgroundSettings)[]).every(
    (key) => a[key] === b[key]
  );

export const getShownMode = (
  mode: ProfileBackgroundMode,
  hasImage: boolean
): ProfileBackgroundMode => (mode === "PAGE" && !hasImage ? "BANNER" : mode);
