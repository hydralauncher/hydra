import type { UserProfile } from "@types";

export const BACKGROUND_DIM_MAX = 90;
export const BACKGROUND_BLUR_MAX = 100;
const BACKGROUND_DIM_DEFAULT = 70;

export interface ProfileBackgroundSettings {
  mode: "BANNER" | "PAGE";
  dim: number;
  blur: number;
}

/** An API without these fields leaves every profile on the banner. */
export const getBackgroundSettings = (
  profile: UserProfile | null
): ProfileBackgroundSettings => ({
  mode: profile?.backgroundMode ?? "BANNER",
  dim: profile?.backgroundDim ?? BACKGROUND_DIM_DEFAULT,
  blur: profile?.backgroundBlur ?? 0,
});
