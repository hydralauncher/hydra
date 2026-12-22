// Physical facts for each platform LaunchBox games were imported for.
//
// Sizes are millimetres and are never taken from a scan: LaunchBox volunteers
// resized most Nintendo covers to shared templates (2100 × 1534 for SNES and
// N64), which squeezes them by about 5%. A scan is stretched back onto the real
// panel instead.
const rest = { yaw: 0.5, pitch: 0.13 };

export const PLATFORMS = {
  "Nintendo Entertainment System": {
    short: "NES",
    media: "cart",
    box: { w: 124, h: 178, d: 25.8, opening: "top" },
    japan: { long: 140, d: 25 },
    cart: {
      shell: "nes",
      ratio: 0.9,
      label: [0.408, 0.02, 0.438, 0.651],
      labelTop: [0, 0, 1, 0.43],
      swatch: [0.46, 0.8, 0.3, 0.1],
      mm: [120, 134, 17.6],
      traced: [108, 17],
    },
    spine: { ground: "edge" },
  },
  "Super Nintendo Entertainment System": {
    short: "SNES",
    media: "cart",
    box: { w: 178, h: 124, d: 30, opening: "side" },
    japan: { long: 190, d: 30 },
    cart: {
      shell: "snes",
      ratio: 1.55,
      label: [0.197, 0.008, 0.609, 0.434],
      labelTop: [0, 0.147, 1, 0.613],
      swatch: [0.35, 0.86, 0.3, 0.08],
      mm: [135.8, 87.6, 19.8],
      traced: [128, 20],
    },
    spine: { ground: "#0b0a0c", mark: ["snes", 0.86, 1] },
  },
  "Nintendo 64": {
    short: "N64",
    media: "cart",
    box: { w: 178, h: 124, d: 30, opening: "side" },
    japan: { long: 178, d: 30 },
    cart: {
      shell: "n64",
      ratio: 1.5,
      label: [0.2575, 0.0858, 0.4825, 0.821],
      swatch: [0.06, 0.45, 0.1, 0.2],
      mm: [115.5, 77.4, 20.3],
      traced: [116, 19],
    },
    spine: { ground: "edge", mark: ["n64", 0.78, 0.96, 0.16] },
  },
  "Nintendo Game Boy": {
    short: "Game Boy",
    media: "cart",
    box: { w: 124, h: 124, d: 23, opening: "top" },
    japan: { long: 110, d: 22 },
    cart: {
      shell: "gb",
      ratio: 0.88,
      label: [0.1326, 0.288, 0.7337, 0.572],
      swatch: [0.25, 0.2, 0.5, 0.05],
      mm: [57, 65, 8.4],
      traced: [57, 8.4],
    },
    spine: { ground: "art", mark: ["nintendo", 0.83, 0.965, 0.37] },
  },
  "Nintendo Game Boy Color": {
    short: "Game Boy Color",
    media: "cart",
    box: { w: 124, h: 124, d: 23, opening: "top" },
    japan: { long: 126, d: 22 },
    // Games that also run on a Game Boy keep its notched shell. Color-only
    // games have a see-through shell, so those are traced from the scan.
    cart: {
      shell: "gb",
      ratio: 0.88,
      needsNotch: true,
      label: [0.1326, 0.288, 0.7337, 0.572],
      swatch: [0.25, 0.2, 0.5, 0.05],
      mm: [57, 65, 8.4],
      traced: [57, 8.4],
    },
    spine: { ground: "art", mark: ["nintendo", 0.83, 0.965, 0.37] },
  },
  "Nintendo Game Boy Advance": {
    short: "Game Boy Advance",
    media: "cart",
    box: { w: 124, h: 124, d: 23, opening: "top" },
    japan: { long: 130, d: 22 },
    cart: {
      shell: "gba",
      ratio: 1.72,
      label: [0.135, 0.232, 0.73, 0.642],
      swatch: [0.035, 0.45, 0.07, 0.35],
      mm: [58, 34.4, 8.9],
      traced: [58, 8.5],
    },
    spine: { ground: "art", mark: ["nintendo", 0.83, 0.965, 0.37] },
  },
  "Sony Playstation": {
    short: "PlayStation",
    media: "disc",
    case: "jewel",
    disc: { back: "#0d0a12" },
    spine: { ground: "#0b0b0d", mark: ["ps1", 0, 0.165] },
  },
  "Sony Playstation 2": {
    short: "PlayStation 2",
    media: "disc",
    case: "ps2",
    spine: { ground: "edge", mark: ["ps2", 0, 0.275] },
  },
  "Nintendo GameCube": {
    short: "GameCube",
    media: "disc",
    case: "gamecube",
    spine: { ground: "edge", mark: ["gamecube", 0.69, 1] },
  },
  "Nintendo Wii": {
    short: "Wii",
    media: "disc",
    case: "wii",
    spine: { ground: "#f4f4f2", mark: ["wii", 0, 0.16] },
  },
  "Sony PSP": {
    short: "PSP",
    media: "disc",
    case: "psp",
    spine: { ground: "edge", mark: ["psp", 0, 0.15] },
  },
  "Sony Playstation 3": {
    short: "PlayStation 3",
    media: "disc",
    case: "ps3",
    spine: { ground: "edge", mark: ["ps3", 0, 0.165] },
  },
  "Sony Playstation 4": {
    short: "PlayStation 4",
    media: "disc",
    case: "ps4",
    spine: { ground: "edge", mark: ["ps4", 0, 0.205] },
  },
};
for (const p of Object.values(PLATFORMS)) p.rest = { ...rest, ...p.rest };
