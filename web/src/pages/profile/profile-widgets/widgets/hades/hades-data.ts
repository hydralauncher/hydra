import { isRecord } from "../slot-game/slot-section";
import { EMPTY_SAMPLE } from "./hades-empty";
import { RES_KEYS } from "./hades-constants";
import type {
  HadesArm,
  HadesAspect,
  HadesBiome,
  HadesBond,
  HadesBoon,
  HadesCompanion,
  HadesFish,
  HadesFishing,
  HadesGods,
  HadesHeard,
  HadesKeepsake,
  HadesKeepsakes,
  HadesLastEscape,
  HadesMirror,
  HadesMirrorRow,
  HadesProfile,
  HadesProphecies,
  HadesProphecy,
  HadesRecordWeapon,
  HadesRecords,
  HadesResources,
  HadesSample,
  HadesSlot,
} from "./hades-types";

type Raw = Record<string, unknown>;

const SAFE_ID = /^[A-Za-z0-9_:.-]+$/;

const num = (source: Raw, key: string, fallback = 0): number => {
  const value = source[key];
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
};

const flag = (source: Raw, key: string, fallback = false): boolean => {
  const value = source[key];
  return typeof value === "boolean" ? value : fallback;
};

const id = (source: Raw, key: string): string => {
  const value = source[key];
  return typeof value === "string" && SAFE_ID.test(value) ? value : "";
};

const idOrNull = (source: Raw, key: string): string | null =>
  id(source, key) || null;

const records = (value: unknown): Raw[] =>
  Array.isArray(value) ? value.filter(isRecord) : [];

const orDefault = <T>(list: T[], fallback: T[]): T[] =>
  list.length > 0 ? list : fallback;

export const readHadesSlots = (value: unknown): HadesSlot[] | null => {
  if (!Array.isArray(value)) return null;
  return value.flatMap((item) => {
    if (!isRecord(item)) return [];
    const slot = num(item, "slot");
    if (!Number.isInteger(slot) || slot < 1) return [];
    return [
      {
        slot,
        hasStats: flag(item, "hasStats"),
        attempts: num(item, "attempts"),
        escapes: num(item, "escapes"),
        totalDarkness: num(item, "totalDarkness"),
      },
    ];
  });
};

export const isUsableHadesSlot = (slot: HadesSlot) => slot.hasStats;

const readProfile = (value: unknown): HadesProfile => {
  const base = EMPTY_SAMPLE.profile;
  if (!isRecord(value)) return base;
  const location = value.location;
  return {
    location:
      typeof location === "string" && SAFE_ID.test(location)
        ? location
        : base.location,
    attempts: num(value, "attempts"),
    escapes: num(value, "escapes"),
    streak: num(value, "streak"),
    heat: num(value, "heat"),
    savedAt: num(value, "savedAt", base.savedAt),
    godMode: flag(value, "godMode"),
    darknessGained: num(value, "darknessGained"),
    totalDarkness: num(value, "totalDarkness"),
    hellMode: flag(value, "hellMode"),
    deaths: num(value, "deaths"),
  };
};

const readGods = (value: unknown): HadesGods => {
  const gods: HadesGods = { ...EMPTY_SAMPLE.gods };
  if (!isRecord(value)) return gods;
  for (const key of Object.keys(gods)) gods[key] = num(value, key);
  return gods;
};

const readHeard = (value: unknown): HadesHeard => {
  const heard: HadesHeard = { ...EMPTY_SAMPLE.heard };
  if (!isRecord(value)) return heard;
  for (const key of Object.keys(heard)) {
    const list = value[key];
    heard[key] = Array.isArray(list)
      ? list.filter(
          (line): line is string =>
            typeof line === "string" && SAFE_ID.test(line)
        )
      : [];
  }
  return heard;
};

const readMirrorRow = (item: Raw): HadesMirrorRow | null => {
  const a = id(item, "a");
  const b = id(item, "b");
  if (!a || !b) return null;
  return {
    a,
    b,
    active: item.active === "b" ? "b" : "a",
    ra: num(item, "ra"),
    rb: num(item, "rb"),
    ma: num(item, "ma"),
    mb: num(item, "mb"),
    open: flag(item, "open", true),
  };
};

const readMirror = (value: unknown): HadesMirror => {
  const base = EMPTY_SAMPLE.mirror;
  if (!isRecord(value)) return base;
  const rows = records(value.rows).flatMap((item) => {
    const row = readMirrorRow(item);
    return row ? [row] : [];
  });
  return {
    rows: orDefault(rows, base.rows),
    swap: flag(value, "swap"),
    darkness: num(value, "darkness"),
    keys: num(value, "keys"),
  };
};

const readBoon = (item: Raw): HadesBoon | null => {
  const boonId = id(item, "id");
  if (!boonId) return null;
  return {
    id: boonId,
    rarity: id(item, "rarity") || "Common",
    from: id(item, "from"),
  };
};

const readBoons = (value: unknown): HadesBoon[] =>
  records(value).flatMap((item) => {
    const boon = readBoon(item);
    return boon ? [boon] : [];
  });

const readLastEscape = (value: unknown): HadesLastEscape | null => {
  if (!isRecord(value)) return null;
  const weapon = id(value, "weapon");
  if (!weapon) return null;
  const target = value.target;
  const message = id(value, "message");
  return {
    weapon,
    aspect: Math.max(1, num(value, "aspect", 1)),
    heat: num(value, "heat"),
    target:
      typeof target === "number" && Number.isFinite(target) ? target : null,
    time: num(value, "time"),
    keepsake: idOrNull(value, "keepsake"),
    ...(message ? { message } : {}),
    boons: readBoons(value.boons),
    hammers: readBoons(value.hammers),
  };
};

const readKeepsake = (item: Raw): HadesKeepsake | null => {
  const keepId = id(item, "id");
  if (!keepId) return null;
  return {
    id: keepId,
    npc: id(item, "npc"),
    rank: num(item, "rank"),
    max: num(item, "max", 3),
    owned: flag(item, "owned"),
    chambers: num(item, "chambers"),
    upgraded: flag(item, "upgraded"),
  };
};

const readCompanion = (item: Raw): HadesCompanion | null => {
  const compId = id(item, "id");
  if (!compId) return null;
  return {
    id: compId,
    npc: id(item, "npc"),
    rank: num(item, "rank"),
    max: num(item, "max", 5),
    owned: flag(item, "owned"),
  };
};

const readKeepsakes = (value: unknown): HadesKeepsakes => {
  const base = EMPTY_SAMPLE.keepsakes;
  if (!isRecord(value)) return base;
  const items = records(value.items).flatMap((item) => {
    const read = readKeepsake(item);
    return read ? [read] : [];
  });
  const companions = records(value.companions).flatMap((item) => {
    const read = readCompanion(item);
    return read ? [read] : [];
  });
  return {
    items: orDefault(items, base.items),
    companions: orDefault(companions, base.companions),
  };
};

const readBond = (item: Raw): HadesBond | null => {
  const bondId = id(item, "id");
  if (!bondId) return null;
  const sup = item.super;
  return {
    id: bondId,
    met: flag(item, "met"),
    hearts: num(item, "hearts"),
    max: Math.max(1, num(item, "max", 1)),
    locked: num(item, "locked"),
    super: Array.isArray(sup)
      ? sup.filter((n): n is number => typeof n === "number")
      : [],
    forged: flag(item, "forged"),
  };
};

const readBonds = (value: unknown): HadesBond[] =>
  orDefault(
    records(value).flatMap((item) => {
      const bond = readBond(item);
      return bond ? [bond] : [];
    }),
    EMPTY_SAMPLE.bonds
  );

const readAspect = (item: Raw): HadesAspect | null => {
  const trait = id(item, "trait");
  if (!trait) return null;
  return {
    i: num(item, "i", 1),
    trait,
    level: num(item, "level"),
    max: num(item, "max", 5),
    unlocked: flag(item, "unlocked"),
  };
};

const readArm = (item: Raw): HadesArm | null => {
  const armId = id(item, "id");
  if (!armId) return null;
  const aspects = records(item.aspects).flatMap((aspect) => {
    const read = readAspect(aspect);
    return read ? [read] : [];
  });
  if (aspects.length === 0) return null;
  return {
    id: armId,
    unlocked: flag(item, "unlocked"),
    aspects,
    equipped: Math.max(1, num(item, "equipped", 1)),
  };
};

const readArms = (value: unknown): HadesArm[] =>
  orDefault(
    records(value).flatMap((item) => {
      const arm = readArm(item);
      return arm ? [arm] : [];
    }),
    EMPTY_SAMPLE.arms
  );

const readRecordWeapon = (item: Raw): HadesRecordWeapon | null => {
  const weaponId = id(item, "id");
  if (!weaponId) return null;
  const best = item.best;
  return {
    id: weaponId,
    runs: num(item, "runs"),
    clears: num(item, "clears"),
    best: typeof best === "number" && Number.isFinite(best) ? best : null,
    heat: num(item, "heat"),
  };
};

const readRecords = (value: unknown): HadesRecords => {
  const base = EMPTY_SAMPLE.records;
  if (!isRecord(value)) return base;
  const weapons = records(value.weapons).flatMap((item) => {
    const read = readRecordWeapon(item);
    return read ? [read] : [];
  });
  return {
    weapons: orDefault(weapons, base.weapons),
    history: num(value, "history"),
  };
};

const readResources = (value: unknown): HadesResources => {
  const resources: HadesResources = {};
  for (const key of RES_KEYS) {
    resources[key] = isRecord(value) ? num(value, key) : 0;
  }
  return resources;
};

const readProphecy = (item: Raw): HadesProphecy | null => {
  const prophecyId = id(item, "id");
  if (!prophecyId) return null;
  return { id: prophecyId, status: idOrNull(item, "status") };
};

const readProphecies = (value: unknown): HadesProphecies => {
  const base = EMPTY_SAMPLE.prophecies;
  if (!isRecord(value)) return base;
  const items = records(value.items).flatMap((item) => {
    const read = readProphecy(item);
    return read ? [read] : [];
  });
  const list = orDefault(items, base.items);
  return { total: Math.max(1, num(value, "total", list.length)), items: list };
};

const readFish = (item: Raw): HadesFish | null => {
  const fishId = id(item, "id");
  if (!fishId) return null;
  return { id: fishId, kind: id(item, "kind"), n: num(item, "n") };
};

const readBiome = (item: Raw): HadesBiome | null => {
  const biome = id(item, "biome");
  if (!biome) return null;
  const fish = records(item.fish).flatMap((entry) => {
    const read = readFish(entry);
    return read ? [read] : [];
  });
  const complete = ["Common", "Rare", "Legendary"].every((kind) =>
    fish.some((entry) => entry.kind === kind)
  );
  return complete ? { biome, fish } : null;
};

const readFishing = (value: unknown): HadesFishing =>
  orDefault(
    records(value).flatMap((item) => {
      const biome = readBiome(item);
      return biome ? [biome] : [];
    }),
    EMPTY_SAMPLE.fishing
  );

export const buildHadesSample = (data: Raw): HadesSample => ({
  profile: readProfile(data.profile),
  gods: readGods(data.gods),
  heard: readHeard(data.heard),
  mirror: readMirror(data.mirror),
  lastEscape: readLastEscape(data.lastEscape),
  keepsakes: readKeepsakes(data.keepsakes),
  bonds: readBonds(data.bonds),
  arms: readArms(data.arms),
  records: readRecords(data.records),
  resources: readResources(data.resources),
  prophecies: readProphecies(data.prophecies),
  fishing: readFishing(data.fishing),
});
