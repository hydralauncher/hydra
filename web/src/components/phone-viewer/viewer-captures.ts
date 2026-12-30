import type { SouvenirControls } from "@renderer/pages/profile/profile-content/souvenir-lightbox";
import type { Capture } from "@renderer/pages/profile/profile-content/showcase/capture-model";
import type { ProfileScreenshot, ProfileSouvenir } from "@types";

export interface PhoneSouvenirControls extends SouvenirControls {
  ownerId: string | null;
  needsContentWarning: (souvenir: ProfileSouvenir) => boolean;
  onOpen: (souvenir: ProfileSouvenir) => boolean;
  onLeave: () => void;
}

export const toShotCapture = (item: ProfileScreenshot): Capture => ({
  source: "shots",
  key: `shots:${item.id}`,
  time: item.capturedAt,
  item,
});

export const toSouvenirCapture = (item: ProfileSouvenir): Capture => ({
  source: "souvenirs",
  key: `souvenirs:${item.id}`,
  time: item.capturedAt,
  item,
});

const LOAD_AHEAD = 3;

export const isNearListEnd = (index: number, length: number) =>
  index >= length - LOAD_AHEAD;

export const needsMoreCaptures = (
  viewedKey: string | null,
  items: Capture[],
  loadedItems: Capture[]
) => {
  if (!viewedKey) return false;
  const isViewed = ({ key }: Capture) => key === viewedKey;
  const index = items.findIndex(isViewed);
  return index >= 0
    ? isNearListEnd(index, items.length)
    : loadedItems.some(isViewed);
};
