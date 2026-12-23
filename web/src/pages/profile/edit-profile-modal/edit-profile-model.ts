import { env } from "@renderer/platform/env";

export const NAME_MIN = 3;
export const NAME_MAX = 24;
export const BIO_MAX = 255;
export const PHOTO_MIN_SIDE = 256;

export const flattenBio = (value: string) => value.replace(/[\r\n]+/g, " ");
export const PIXEL_AVATAR_SIZE = 256;

export const buildPixelAvatarUrl = (seed: string, size = PIXEL_AVATAR_SIZE) =>
  `${env.apiUrl}/avatars?seed=${encodeURIComponent(seed)}&size=${size}`;
