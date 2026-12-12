/**
 * The name a classics card shows for a result's `platform`, which is
 * LaunchBox's name ("Sony Playstation 4"): the console's own spelling without
 * the maker. Same table as the desktop app's `platform_label`
 * (`crates/hydra-gpui/src/pages/catalogue/data.rs`).
 */
const PLATFORM_LABELS: Record<string, string> = {
  "Sony Playstation": "PlayStation",
  "Sony Playstation 2": "PlayStation 2",
  "Sony Playstation 3": "PlayStation 3",
  "Sony Playstation 4": "PlayStation 4",
  "Sony PSP": "PSP",
  "Nintendo Entertainment System": "NES",
  "Super Nintendo Entertainment System": "SNES",
  "Nintendo GameCube": "GameCube",
  "Nintendo Wii": "Wii",
  "Nintendo Game Boy": "Game Boy",
  "Nintendo Game Boy Color": "Game Boy Color",
  "Nintendo Game Boy Advance": "Game Boy Advance",
};

export function platformLabel(platform: string): string {
  return PLATFORM_LABELS[platform] ?? platform;
}
