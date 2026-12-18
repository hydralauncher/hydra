export const NAME_MIN = 3;
export const NAME_MAX = 24;
export const BIO_MAX = 255;
export const PHOTO_MIN_SIDE = 256;

export const flattenBio = (value: string) => value.replace(/[\r\n]+/g, " ");
