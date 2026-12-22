import type {
  HadesArm,
  HadesBiome,
  HadesBond,
  HadesCompanion,
  HadesKeepsake,
  HadesMirrorRow,
  HadesSample,
} from "./hades-types";

const GOD_KEYS = [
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

const RESOURCE_KEYS = [
  "MetaPoints",
  "Gems",
  "LockKeys",
  "GiftPoints",
  "SuperGems",
  "SuperLockKeys",
  "SuperGiftPoints",
] as const;

const MIRROR_ROWS: readonly (readonly [string, string, number, number])[] = [
  ["BackstabMetaUpgrade", "FirstStrikeMetaUpgrade", 5, 5],
  ["DoorHealMetaUpgrade", "DarknessHealMetaUpgrade", 3, 2],
  ["ExtraChanceMetaUpgrade", "ExtraChanceReplenishMetaUpgrade", 3, 1],
  ["StaminaMetaUpgrade", "PerfectDashMetaUpgrade", 1, 1],
  ["StoredAmmoVulnerabilityMetaUpgrade", "StoredAmmoSlowMetaUpgrade", 5, 5],
  ["AmmoMetaUpgrade", "ReloadAmmoMetaUpgrade", 2, 2],
  ["MoneyMetaUpgrade", "InterestMetaUpgrade", 10, 3],
  ["HealthMetaUpgrade", "HighHealthDamageMetaUpgrade", 10, 5],
  ["VulnerabilityEffectBonusMetaUpgrade", "GodEnhancementMetaUpgrade", 2, 2],
  ["RareBoonDropMetaUpgrade", "RunProgressRewardMetaUpgrade", 40, 10],
  ["EpicBoonDropMetaUpgrade", "DuoRarityBoonDropMetaUpgrade", 20, 10],
  ["RerollMetaUpgrade", "RerollPanelMetaUpgrade", 8, 4],
];

const KEEPSAKES: readonly (readonly [string, string])[] = [
  ["MaxHealthKeepsakeTrait", "NPC_Cerberus_01"],
  ["DirectionalArmorTrait", "NPC_Achilles_01"],
  ["BackstabAlphaStrikeTrait", "NPC_Nyx_01"],
  ["PerfectClearDamageBonusTrait", "NPC_Thanatos_01"],
  ["ShopDurationTrait", "NPC_Charon_01"],
  ["BonusMoneyTrait", "NPC_Hypnos_01"],
  ["LowHealthDamageTrait", "NPC_FurySister_01"],
  ["DistanceDamageTrait", "NPC_Orpheus_01"],
  ["LifeOnUrnTrait", "NPC_Dusa_01"],
  ["ReincarnationTrait", "NPC_Skelly_01"],
  ["ForceZeusBoonTrait", "ZeusUpgrade"],
  ["ForcePoseidonBoonTrait", "PoseidonUpgrade"],
  ["ForceAthenaBoonTrait", "AthenaUpgrade"],
  ["ForceAphroditeBoonTrait", "AphroditeUpgrade"],
  ["ForceAresBoonTrait", "AresUpgrade"],
  ["ForceArtemisBoonTrait", "ArtemisUpgrade"],
  ["ForceDionysusBoonTrait", "DionysusUpgrade"],
  ["FastClearDodgeBonusTrait", "HermesUpgrade"],
  ["ForceDemeterBoonTrait", "DemeterUpgrade"],
  ["ChaosBoonTrait", "TrialUpgrade"],
  ["VanillaTrait", "NPC_Sisyphus_01"],
  ["ShieldBossTrait", "NPC_Eurydice_01"],
  ["ShieldAfterHitTrait", "NPC_Patroclus_01"],
  ["ChamberStackTrait", "NPC_Persephone_Home_01"],
  ["HadesShoutKeepsake", "NPC_Hades_01"],
];

const COMPANIONS: readonly (readonly [string, string])[] = [
  ["FuryAssistTrait", "NPC_FurySister_01"],
  ["ThanatosAssistTrait", "NPC_Thanatos_01"],
  ["SisyphusAssistTrait", "NPC_Sisyphus_01"],
  ["SkellyAssistTrait", "NPC_Skelly_01"],
  ["DusaAssistTrait", "NPC_Dusa_01"],
  ["AchillesPatroclusAssistTrait", "NPC_Achilles_01"],
];

const BONDS: readonly (readonly [string, number, number, readonly number[]])[] =
  [
    ["NPC_Hades_01", 5, 2, []],
    ["NPC_Nyx_01", 9, 7, [7, 8, 9]],
    ["NPC_Thanatos_01", 10, 7, [7, 8, 9, 10]],
    ["NPC_FurySister_01", 10, 7, [7, 8, 9, 10]],
    ["NPC_Hypnos_01", 8, 7, [7, 8]],
    ["NPC_Charon_01", 7, 7, [7]],
    ["NPC_Achilles_01", 9, 7, [7, 8, 9]],
    ["NPC_Patroclus_01", 8, 7, [7, 8]],
    ["NPC_Orpheus_01", 8, 7, [7, 8]],
    ["NPC_Eurydice_01", 8, 7, [7, 8]],
    ["NPC_Sisyphus_01", 9, 7, [7, 8, 9]],
    ["NPC_Dusa_01", 10, 7, [7, 8, 9, 10]],
    ["NPC_Skelly_01", 9, 7, [7, 8, 9]],
    ["NPC_Cerberus_01", 9, 7, [7, 8, 9]],
    ["NPC_Persephone_Home_01", 9, 7, [7, 8, 9]],
    ["TrialUpgrade", 8, 7, [7, 8]],
    ["ZeusUpgrade", 7, 7, [7]],
    ["PoseidonUpgrade", 7, 7, [7]],
    ["AthenaUpgrade", 7, 7, [7]],
    ["AphroditeUpgrade", 7, 7, [7]],
    ["AresUpgrade", 7, 7, [7]],
    ["ArtemisUpgrade", 7, 7, [7]],
    ["DionysusUpgrade", 7, 7, [7]],
    ["HermesUpgrade", 8, 7, [7, 8]],
    ["DemeterUpgrade", 7, 7, [7]],
  ];

const ARMS: readonly (readonly [string, readonly string[]])[] = [
  [
    "SwordWeapon",
    [
      "SwordBaseUpgradeTrait",
      "SwordCriticalParryTrait",
      "DislodgeAmmoTrait",
      "SwordConsecrationTrait",
    ],
  ],
  [
    "SpearWeapon",
    [
      "SpearBaseUpgradeTrait",
      "SpearTeleportTrait",
      "SpearWeaveTrait",
      "SpearSpinTravel",
    ],
  ],
  [
    "ShieldWeapon",
    [
      "ShieldBaseUpgradeTrait",
      "ShieldRushBonusProjectileTrait",
      "ShieldTwoShieldTrait",
      "ShieldLoadAmmoTrait",
    ],
  ],
  [
    "BowWeapon",
    [
      "BowBaseUpgradeTrait",
      "BowMarkHomingTrait",
      "BowLoadAmmoTrait",
      "BowBondTrait",
    ],
  ],
  [
    "FistWeapon",
    [
      "FistBaseUpgradeTrait",
      "FistVacuumTrait",
      "FistWeaveTrait",
      "FistDetonateTrait",
    ],
  ],
  [
    "GunWeapon",
    [
      "GunBaseUpgradeTrait",
      "GunGrenadeSelfEmpowerTrait",
      "GunManualReloadTrait",
      "GunLoadedGrenadeTrait",
    ],
  ],
];

const PROPHECIES: readonly string[] = [
  "OlympianReunion",
  "EpilogueSetUp",
  "FirstClear",
  "MeetOlympians",
  "MeetChthonicGods",
  "NyxChaosReunion",
  "AchillesPatroclusReunion_A",
  "AchillesPatroclusReunion_B",
  "AchillesPatroclusReunion_C",
  "OrpheusRelease",
  "OrpheusEurydiceReunion",
  "SisyphusLiberation",
  "SkellyTrueDeath",
  "SkellyTrueDeath_B",
  "DusaLoungeRenovation",
  "ChaosKeepsakeEscape",
  "PoseidonBeatTheseus",
  "AresEarnKills",
  "HermesBeatCharon",
  "AthenaUpgrades",
  "ZeusUpgrades",
  "PoseidonUpgrades",
  "AphroditeUpgrades",
  "AresUpgrades",
  "ArtemisUpgrades",
  "DionysusUpgrades",
  "HermesUpgrades",
  "DemeterUpgrades",
  "LegendaryUpgrades",
  "SynergyUpgrades",
  "ChaosBlessings",
  "ChaosCurses",
  "WeaponUnlocks",
  "SwordHammerUpgrades",
  "ArthurAspectEscape",
  "RamaAspectEscape",
  "BeowulfAspectEscape",
  "GilgameshAspectEscape",
  "LuciferAspectEscape",
  "BowHammerUpgrades",
  "ShieldHammerUpgrades",
  "SpearHammerUpgrades",
  "GuanYuAspectEscape",
  "FistHammerUpgrades",
  "GunHammerUpgrades",
  "WeaponClears",
  "WeaponAspects",
  "PactUpgrades",
  "EliteAttributeKills",
  "MiniBossKills",
  "CosmeticsSmall",
  "CodexSmall",
  "WellShopItems",
  "MirrorUpgrades",
  "KeepsakesQuest",
  "PoseidonFish",
  "MusicLessons",
  "FirstSkellyStatue",
];

const FISH_BIOMES = [
  "Tartarus",
  "Asphodel",
  "Elysium",
  "Styx",
  "Surface",
  "Chaos",
] as const;

const FISH_KINDS = ["Common", "Rare", "Legendary"] as const;

const KEEPSAKE_MAX_RANK = 3;
const COMPANION_MAX_RANK = 5;
const ASPECT_MAX_LEVEL = 5;

const zeroes = (keys: readonly string[]) =>
  Object.fromEntries(keys.map((key) => [key, 0]));

const mirrorRow = ([a, b, ma, mb]: readonly [
  string,
  string,
  number,
  number,
]): HadesMirrorRow => ({
  a,
  b,
  active: "a",
  ra: 0,
  rb: 0,
  ma,
  mb,
  open: false,
});

const keepsake = ([id, npc]: readonly [string, string]): HadesKeepsake => ({
  id,
  npc,
  rank: 0,
  max: KEEPSAKE_MAX_RANK,
  owned: false,
  chambers: 0,
  upgraded: false,
});

const companion = ([id, npc]: readonly [string, string]): HadesCompanion => ({
  id,
  npc,
  rank: 0,
  max: COMPANION_MAX_RANK,
  owned: false,
});

const bond = ([id, max, locked, superHearts]: readonly [
  string,
  number,
  number,
  readonly number[],
]): HadesBond => ({
  id,
  met: false,
  hearts: 0,
  max,
  locked,
  super: [...superHearts],
  forged: false,
});

const arm = (
  [id, traits]: readonly [string, readonly string[]],
  index: number
): HadesArm => {
  const unlocked = index === 0;
  return {
    id,
    unlocked,
    aspects: traits.map((trait, aspect) => {
      const open = unlocked && aspect === 0;
      return {
        i: aspect + 1,
        trait,
        level: open ? 1 : 0,
        max: ASPECT_MAX_LEVEL,
        unlocked: open,
      };
    }),
    equipped: 1,
  };
};

const biome = (name: string): HadesBiome => ({
  biome: name,
  fish: FISH_KINDS.map((kind) => ({
    id: `Fish_${name}_${kind}_01`,
    kind,
    n: 0,
  })),
});

export const EMPTY_SAMPLE: HadesSample = {
  profile: {
    location: "Location_Home",
    attempts: 0,
    escapes: 0,
    streak: 0,
    heat: 0,
    savedAt: 1765734000,
    godMode: false,
    darknessGained: 0,
    totalDarkness: 0,
    hellMode: false,
    deaths: 0,
  },
  gods: zeroes(GOD_KEYS),
  heard: Object.fromEntries(GOD_KEYS.map((key) => [key, []])),
  mirror: {
    rows: MIRROR_ROWS.map(mirrorRow),
    swap: false,
    darkness: 0,
    keys: 0,
  },
  lastEscape: null,
  keepsakes: {
    items: KEEPSAKES.map(keepsake),
    companions: COMPANIONS.map(companion),
  },
  bonds: BONDS.map(bond),
  arms: ARMS.map(arm),
  records: {
    weapons: ARMS.map(([id]) => ({
      id,
      runs: 0,
      clears: 0,
      best: null,
      heat: 0,
    })),
    history: 0,
  },
  resources: zeroes(RESOURCE_KEYS),
  prophecies: {
    total: 58,
    items: PROPHECIES.map((id) => ({ id, status: null })),
  },
  fishing: FISH_BIOMES.map(biome),
};
