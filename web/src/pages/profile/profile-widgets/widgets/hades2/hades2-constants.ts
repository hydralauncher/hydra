export type Hades2SizeKey =
  | "1x1"
  | "2x1"
  | "3x1"
  | "4x1"
  | "1x3"
  | "2x2"
  | "3x2"
  | "4x2"
  | "2x3"
  | "3x3"
  | "4x3";

export const NAT: Record<Hades2SizeKey, readonly [number, number]> = {
  "1x1": [276, 168],
  "2x1": [568, 168],
  "3x1": [860, 168],
  "4x1": [1152, 168],
  "1x3": [276, 536],
  "2x2": [568, 352],
  "3x2": [860, 352],
  "4x2": [1152, 352],
  "2x3": [568, 536],
  "3x3": [860, 536],
  "4x3": [1152, 536],
};

export const MAX_FIT_SCALE = 1.2;

export const DEFAULT_LOCATION = "Location_Home";

export const TIP_DEFAULT_COLOR = "#7ff0c7";
export const TIP_LOCKED_COLOR = "#b9a9d6";
export const TIP_GOLD_COLOR = "#ffd27a";
export const TIP_KEEPSAKE_COLOR = "#d9a6ff";
export const TIP_FAIL_COLOR = "#ff9a7a";

export const GODLIST = [
  "ZeusUpgrade",
  "HeraUpgrade",
  "PoseidonUpgrade",
  "ApolloUpgrade",
  "AphroditeUpgrade",
  "HermesUpgrade",
  "DemeterUpgrade",
  "HestiaUpgrade",
  "HephaestusUpgrade",
  "AresUpgrade",
] as const;

export const godName = (id: string) => id.replace("Upgrade", "");

export const LOOT_COLOR: Record<string, readonly [number, number, number]> = {
  ZeusUpgrade: [255, 255, 64],
  HeraUpgrade: [32, 128, 255],
  PoseidonUpgrade: [0, 200, 255],
  ApolloUpgrade: [255, 128, 32],
  AphroditeUpgrade: [255, 50, 240],
  HermesUpgrade: [255, 90, 0],
  DemeterUpgrade: [128, 96, 255],
  HestiaUpgrade: [255, 46, 12],
  HephaestusUpgrade: [255, 90, 0],
  AresUpgrade: [255, 0, 0],
};

export const RARITY_COLOR: Record<string, string> = {
  Common: "#cfd6d2",
  Rare: "#2f9bff",
  Epic: "#b04bff",
  Heroic: "#ff4040",
  Legendary: "#ffc95e",
  Duo: "#7dffc9",
};

export const GOD_BOON_RARITIES = ["Common", "Rare", "Epic", "Heroic"] as const;
export const GOD_BOON_STEP = 150;

export const CARD_NUMBER: Record<string, string> = {
  ChanneledCast: "01",
  HealthRegen: "02",
  LowManaDamageBonus: "03",
  CastCount: "12",
  SorceryRegenUpgrade: "05",
  CastBuff: "06",
  BonusHealth: "07",
  BonusDodge: "08",
  ManaOverTime: "09",
  MagicCrit: "04",
  SprintShield: "11",
  LastStand: "10",
  MaxHealthPerRoom: "13",
  StatusVulnerability: "14",
  ChanneledBlock: "15",
  DoorReroll: "21",
  StartingGold: "17",
  MetaToRunUpgrade: "18",
  RarityBoost: "19",
  BonusRarity: "20",
  TradeOff: "16",
  ScreenReroll: "22",
  LowHealthBonus: "23",
  EpicRarityBoost: "24",
  CardDraw: "25",
};

export const DEFAULT_CARD_NUMBER = "01";
export const MAX_INSIGHT_LEVEL = 3;
export const MAX_RANK = 50;

export const BIOME_BY_LETTER: Record<string, string> = {
  F: "Erebus",
  G: "Oceanus",
  H: "Fields",
  I: "Tartarus",
  N: "Ephyra",
  O: "Ships",
  P: "Olympus",
  Q: "Olympus",
};
export const DEFAULT_BIOME_LETTER = "F";

export const BASE_ASPECTS = new Set([
  "BaseStaffAspect",
  "DaggerBackstabAspect",
  "TorchSpecialDurationAspect",
  "AxeRecoveryAspect",
  "LobAmmoBoostAspect",
  "BaseSuitAspect",
]);

export const PET_BY_FAMILIAR: Record<string, string> = {
  CatFamiliar: "cat",
  FrogFamiliar: "frog",
  RavenFamiliar: "raven",
  HoundFamiliar: "hound",
  PolecatFamiliar: "polecat",
};

export const PET_PREFIX: Record<string, string> = {
  CatFamiliar: "Cat",
  FrogFamiliar: "Frog",
  RavenFamiliar: "Raven",
  HoundFamiliar: "Hound",
  PolecatFamiliar: "Polecat",
};

export const PET_SIZE: Record<string, readonly [number, number]> = {
  frog: [510, 274],
  cat: [408, 212],
  raven: [478, 252],
  hound: [622, 336],
  polecat: [518, 270],
};

export const PET_LOOKS: Record<string, readonly string[]> = {
  frog: ["Default", "Chthonic", "Cute", "Moon", "Nightmare", "Hell"],
  cat: ["Default", "Chthonic", "Hell", "Moon", "Nightmare", "Chaos"],
  raven: ["Default", "Chthonic", "Cute", "Moon", "Nightmare", "Hell"],
  hound: ["Default", "Chaos", "Hell", "Moon", "Nightmare", "Cute"],
  polecat: ["Default", "Chthonic", "Cute", "Hell", "Nightmare", "Moon"],
};

export const FAMILIAR_STATS: Record<string, readonly string[]> = {
  cat: ["attack", "uses", "laststandheal"],
  frog: ["uses", "damage", "healthbonus"],
  hound: ["attack", "uses", "manabonus"],
  polecat: ["uses", "damage", "dodgebonus"],
  raven: ["attack", "uses", "critchancebonus"],
};

export const FALLBACK_FAMILIAR = "FrogFamiliar";

export const KEEPSAKE_COLUMNS = 11;
export const KEEPSAKE_CELL = { w: 115.5, h: 176 } as const;
const KEEPSAKE_FIRST_X = 82;
const KEEPSAKE_POST_NUDGE = { first: 10, last: -6 } as const;

export const keepsakeX = (index: number) => {
  const column = index % KEEPSAKE_COLUMNS;
  let nudge = 0;
  if (column === 0) nudge = KEEPSAKE_POST_NUDGE.first;
  if (column === KEEPSAKE_COLUMNS - 1) nudge = KEEPSAKE_POST_NUDGE.last;
  return KEEPSAKE_FIRST_X + column * KEEPSAKE_CELL.w + nudge;
};
export const keepsakeY = (index: number) =>
  155 + Math.floor(index / KEEPSAKE_COLUMNS) * KEEPSAKE_CELL.h;

export type HandRect = readonly [number, number, number, number];

export const BONE_SHEET = [1279, 468] as const;

export const BONE_X: readonly (number | null)[] = [
  0,
  67,
  133,
  181,
  248,
  295,
  324,
  354,
  403,
  444,
  470,
  null,
  507,
  566,
  613,
  674,
  747,
  800,
  854,
  895,
  944,
  997,
  1045,
  1078,
  1111,
  1143,
  1176,
  1199,
  1224,
  1252,
];

export const HAND_BONES: readonly (HandRect | null)[] = [
  [284, 669, 65, 104],
  [292, 762, 64, 378],
  [349, 672, 46, 468],
  [270, 621, 65, 47],
  [337, 634, 45, 32],
  [371, 632, 27, 26],
  [380, 601, 28, 35],
  [346, 579, 47, 55],
  [307, 582, 39, 63],
  [283, 587, 24, 29],
  [248, 589, 35, 31],
  null,
  [251, 412, 57, 173],
  [310, 410, 45, 170],
  [347, 434, 59, 145],
  [377, 471, 71, 117],
  [425, 398, 51, 73],
  [376, 323, 52, 111],
  [312, 285, 39, 116],
  [239, 306, 47, 105],
  [169, 413, 51, 84],
  [144, 362, 46, 54],
  [240, 235, 31, 68],
  [320, 209, 31, 72],
  [401, 243, 30, 79],
  [458, 352, 31, 48],
  [470, 304, 21, 44],
  [409, 192, 23, 48],
  [328, 150, 26, 56],
  [241, 183, 25, 49],
];

export const HAND_BACKING: HandRect = [71, 56, 484, 1084];
export const HAND_BUTTON: HandRect = [56, 42, 140, 191];
export const HAND_VIDEO: HandRect = [19, 0, 576, 1080];

export const SLOT_MARGINS: Partial<
  Record<
    Hades2SizeKey,
    { left: number; top: number; right: number; bottom: number }
  >
> = {
  "1x3": { left: 2.5, top: 2, right: 3, bottom: 9.5 },
  "2x1": { left: 5.5, top: 2, right: 1.5, bottom: 2 },
  "3x1": { left: 5.5, top: 2, right: 1.5, bottom: 2 },
};
