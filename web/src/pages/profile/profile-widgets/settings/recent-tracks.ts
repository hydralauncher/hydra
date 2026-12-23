import type { MusicTrack } from "../widgets/itunes-api";

const STORAGE_KEY = "profile-music-recent-tracks";
const MAX_RECENT = 4;

const isTrack = (value: unknown): value is MusicTrack => {
  if (!value || typeof value !== "object") return false;
  const track = value as Partial<MusicTrack>;
  return (
    typeof track.id === "string" &&
    typeof track.title === "string" &&
    typeof track.artist === "string" &&
    typeof track.album === "string" &&
    typeof track.previewUrl === "string" &&
    typeof track.storeUrl === "string"
  );
};

export function readRecentTracks(): MusicTrack[] {
  try {
    const stored: unknown = JSON.parse(
      localStorage.getItem(STORAGE_KEY) ?? "[]"
    );
    return Array.isArray(stored)
      ? stored.filter(isTrack).slice(0, MAX_RECENT)
      : [];
  } catch {
    return [];
  }
}

export function rememberTrack(track: MusicTrack): MusicTrack[] {
  const recent = [
    track,
    ...readRecentTracks().filter((item) => item.id !== track.id),
  ].slice(0, MAX_RECENT);
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(recent));
  } catch {
    return recent;
  }
  return recent;
}
