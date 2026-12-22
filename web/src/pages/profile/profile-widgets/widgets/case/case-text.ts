export const CASE_PLATFORMS: readonly {
  key: string;
  platform: string;
  label: string;
}[] = [
  { key: "ps1", platform: "Sony Playstation", label: "PlayStation" },
  { key: "ps2", platform: "Sony Playstation 2", label: "PlayStation 2" },
  { key: "ps3", platform: "Sony Playstation 3", label: "PlayStation 3" },
  { key: "ps4", platform: "Sony Playstation 4", label: "PlayStation 4" },
  { key: "psp", platform: "Sony PSP", label: "PSP" },
  { key: "nes", platform: "Nintendo Entertainment System", label: "NES" },
  {
    key: "snes",
    platform: "Super Nintendo Entertainment System",
    label: "Super Nintendo",
  },
  { key: "n64", platform: "Nintendo 64", label: "Nintendo 64" },
  { key: "gamecube", platform: "Nintendo GameCube", label: "GameCube" },
  { key: "wii", platform: "Nintendo Wii", label: "Wii" },
  { key: "gb", platform: "Nintendo Game Boy", label: "Game Boy" },
  { key: "gbc", platform: "Nintendo Game Boy Color", label: "Game Boy Color" },
  {
    key: "gba",
    platform: "Nintendo Game Boy Advance",
    label: "Game Boy Advance",
  },
];

export const consoleLabel = (platform: string) =>
  CASE_PLATFORMS.find((item) => item.platform === platform)?.label ?? platform;

const NAMED_REGIONS = ["na", "eu", "uk", "jp", "ca", "asia"];

export const regionKey = (region: string) =>
  NAMED_REGIONS.includes(region) ? `widget_case_region_${region}` : null;

export const joinDetails = (parts: readonly (string | number | null)[]) =>
  parts.filter(Boolean).join(" · ");
