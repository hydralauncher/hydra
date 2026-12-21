import { fitLogo, type CaseLogo } from "./engine/logo.js";
import type { CaseCaption } from "./case-settings-model";

const MARGIN = 32;
const CAPTION_PADDING = 24;
const LINE = 20;
const DETAILS_LINE = 18;
const LOGO_DETAILS_LINE = 24;
const LETTER_WIDTH = 0.57;
const LOGO_WIDTH = { narrow: 220, wide: 320 };
const LOGO_HEIGHTS = [56, 64, 76];

interface CaptionInput {
  size: { w: number; h: number };
  width: number;
  height: number;
  title: string;
  logo: CaseLogo | null;
  caption: CaseCaption;
  details: boolean;
}

export interface CaptionPlan {
  shows: CaseCaption;
  details: boolean;
  logo: { width: number; height: number } | null;
  fontSize: number;
  captionHeight: number;
  caseHeight: number;
}

export const hasCaptionRoom = (size: { h: number }) => size.h > 1;

export const logoSize = (
  logo: CaseLogo | null,
  size: { w: number; h: number }
) =>
  fitLogo(
    logo,
    size.w > 1 ? LOGO_WIDTH.wide : LOGO_WIDTH.narrow,
    LOGO_HEIGHTS[Math.min(size.w + size.h - 3, LOGO_HEIGHTS.length - 1)]
  );

export const isLogoReadable = (logo: CaseLogo) =>
  fitLogo(logo, LOGO_WIDTH.wide, LOGO_HEIGHTS[LOGO_HEIGHTS.length - 1]) !==
  null;

export function planCaption({
  size,
  width,
  height,
  title,
  logo,
  caption,
  details,
}: CaptionInput): CaptionPlan {
  const fontSize = size.w > 1 ? 16 : 14;
  if (!hasCaptionRoom(size)) {
    return {
      shows: "none",
      details: false,
      logo: null,
      fontSize,
      captionHeight: 0,
      caseHeight: height,
    };
  }
  const fitted = caption === "logo" ? logoSize(logo, size) : null;
  const shows = caption === "logo" && !fitted ? "name" : caption;
  const isLong = title.length * fontSize * LETTER_WIDTH > width - MARGIN;
  const nameHeight = isLong ? LINE * 2 : LINE;
  let headHeight = 0;
  if (shows === "logo") headHeight = fitted?.height ?? 0;
  if (shows === "name") headHeight = nameHeight;
  const detailsHeight = shows === "logo" ? LOGO_DETAILS_LINE : DETAILS_LINE;
  const captionHeight =
    headHeight || details
      ? CAPTION_PADDING + headHeight + (details ? detailsHeight : 0)
      : 0;
  return {
    shows,
    details,
    logo: fitted,
    fontSize,
    captionHeight,
    caseHeight: height - captionHeight,
  };
}
