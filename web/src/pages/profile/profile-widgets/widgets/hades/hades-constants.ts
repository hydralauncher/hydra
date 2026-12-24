export const GODLIST = [
  "ZeusUpgrade",
  "PoseidonUpgrade",
  "AthenaUpgrade",
  "AphroditeUpgrade",
  "AresUpgrade",
  "ArtemisUpgrade",
  "DionysusUpgrade",
  "HermesUpgrade",
  "DemeterUpgrade",
  "TrialUpgrade",
] as const;

export const GOD_COLOR: Record<string, readonly [number, number, number]> = {
  ZeusUpgrade: [255, 203, 44],
  PoseidonUpgrade: [44, 255, 193],
  AthenaUpgrade: [0, 12, 255],
  AphroditeUpgrade: [255, 0, 246],
  AresUpgrade: [255, 0, 0],
  ArtemisUpgrade: [162, 255, 0],
  DionysusUpgrade: [132, 0, 255],
  HermesUpgrade: [255, 84, 44],
  DemeterUpgrade: [138, 132, 255],
  TrialUpgrade: [101, 1, 177],
};

export const GOD_DIM: Record<string, readonly [number, number]> = {
  ZeusUpgrade: [560, 418],
  PoseidonUpgrade: [560, 338],
  AthenaUpgrade: [423, 560],
  AphroditeUpgrade: [452, 560],
  AresUpgrade: [560, 490],
  ArtemisUpgrade: [560, 516],
  DionysusUpgrade: [543, 560],
  HermesUpgrade: [560, 440],
  DemeterUpgrade: [512, 560],
  TrialUpgrade: [388, 560],
};

export const GOD_FACE: Record<string, readonly [number, number]> = {
  ZeusUpgrade: [0.6, 0.24],
  PoseidonUpgrade: [0.485, 0.4],
  AthenaUpgrade: [0.38, 0.33],
  AphroditeUpgrade: [0.5, 0.22],
  AresUpgrade: [0.49, 0.17],
  ArtemisUpgrade: [0.57, 0.33],
  DionysusUpgrade: [0.4, 0.28],
  HermesUpgrade: [0.53, 0.31],
  DemeterUpgrade: [0.455, 0.17],
  TrialUpgrade: [0.52, 0.26],
};

export const RCOL: Record<string, string> = {
  Common: "#ffffff",
  Rare: "#008aff",
  Epic: "#9d12ff",
  Heroic: "#f86059",
  Legendary: "#ff9000",
  Duo: "#d2ff61",
};

export const RAR: Record<string, string> = {
  Common: "common",
  Rare: "rare",
  Epic: "epic",
  Heroic: "heroic",
  Legendary: "legendary",
  Duo: "duo",
};

export const RES_KEYS = [
  "MetaPoints",
  "Gems",
  "LockKeys",
  "GiftPoints",
  "SuperGems",
  "SuperLockKeys",
  "SuperGiftPoints",
] as const;

export type HadesSizeKey =
  | "1x1"
  | "3x3"
  | "1x2"
  | "1x3"
  | "2x1"
  | "3x1"
  | "4x1"
  | "2x2"
  | "3x2"
  | "4x2"
  | "2x3"
  | "4x3"
  | "2x4";

export const NAT: Record<HadesSizeKey, readonly [number, number]> = {
  "1x1": [276, 168],
  "3x3": [860, 536],
  "1x2": [276, 352],
  "1x3": [276, 536],
  "2x1": [568, 168],
  "3x1": [860, 168],
  "4x1": [1152, 168],
  "2x2": [568, 352],
  "3x2": [860, 352],
  "4x2": [1152, 352],
  "2x3": [568, 536],
  "4x3": [1152, 536],
  "2x4": [568, 720],
};

export const ORB_ORIGIN = { x: 0.5, y: 320 / 405 } as const;

export const MAX_FIT_SCALE = 1.2;

export const NO_PICKS_GOD_COUNT = 5;
