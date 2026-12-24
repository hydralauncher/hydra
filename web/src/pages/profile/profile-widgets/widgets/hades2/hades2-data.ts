import { isRecord } from "../slot-game/slot-section";
import {
  isSafeId,
  mapRecords,
  readFlag,
  readId,
  readNum,
  readOptionalNum,
  type Raw,
} from "../slot-game/raw-read";
import { DEFAULT_LOCATION, GODLIST } from "./hades2-constants";
import type {
  Hades2Arcana,
  Hades2Arm,
  Hades2Aspect,
  Hades2Boon,
  Hades2Card,
  Hades2Data,
  Hades2Familiar,
  Hades2Familiars,
  Hades2Gather,
  Hades2GodBoon,
  Hades2Keepsake,
  Hades2Keepsakes,
  Hades2Night,
  Hades2Profile,
  Hades2Records,
  Hades2RouteValues,
  Hades2Routes,
  Hades2Slot,
} from "./hades2-types";

export const readHades2Slots = (value: unknown): Hades2Slot[] | null => {
  if (!Array.isArray(value)) return null;
  return value.flatMap((item) => {
    if (!isRecord(item)) return [];
    const slot = readNum(item, "slot");
    if (!Number.isInteger(slot) || slot < 1) return [];
    return [
      {
        slot,
        hasStats: readFlag(item, "hasStats"),
        runs: readNum(item, "runs"),
        clears: readNum(item, "clears"),
        grasp: readNum(item, "grasp"),
      },
    ];
  });
};

export const isUsableHades2Slot = (slot: Hades2Slot) => slot.hasStats;

const asRaw = (value: unknown): Raw => (isRecord(value) ? value : {});

const readProfile = (value: unknown): Hades2Profile => {
  const source = asRaw(value);
  const location = readId(source, "location");
  return {
    location: location || DEFAULT_LOCATION,
    runs: readNum(source, "runs"),
    clears: readNum(source, "clears"),
    grasp: readNum(source, "grasp"),
    savedAt: readNum(source, "savedAt"),
    godMode: readFlag(source, "godMode"),
    trueEnding: readFlag(source, "trueEnding"),
  };
};

const readRouteValues = (value: unknown): Hades2RouteValues => {
  const source = asRaw(value);
  return {
    underworld: readOptionalNum(source, "underworld"),
    surface: readOptionalNum(source, "surface"),
  };
};

const readRoutes = (value: unknown): Hades2Routes => {
  const source = asRaw(value);
  const clears = asRaw(source.clears);
  return {
    clears: {
      underworld: readNum(clears, "underworld"),
      surface: readNum(clears, "surface"),
    },
    fastest: readRouteValues(source.fastest),
    fear: readRouteValues(source.fear),
  };
};

const readBoon = (item: Raw): Hades2Boon | null => {
  const id = readId(item, "id");
  if (!id) return null;
  return {
    id,
    r: readId(item, "r") || "Common",
    god: readId(item, "god"),
  };
};

const readNight = (value: unknown): Hades2Night | null => {
  if (!isRecord(value)) return null;
  const weapon = readId(value, "weapon");
  if (!weapon) return null;
  const aspect = readId(value, "aspect");
  const killedBy = readId(value, "killedBy");
  return {
    route: value.route === "surface" ? "surface" : "underworld",
    cleared: readFlag(value, "cleared"),
    time: readNum(value, "time"),
    fear: readNum(value, "fear"),
    weapon,
    aspect: aspect || null,
    boons: mapRecords(value.boons, readBoon),
    hammers: mapRecords(value.hammers, (item) => readId(item, "id") || null),
    end: readId(value, "end"),
    killedBy: killedBy || null,
  };
};

const readCard = (item: Raw): Hades2Card | null => {
  const id = readId(item, "id");
  if (!id) return null;
  return {
    id,
    cost: readNum(item, "cost"),
    on: readFlag(item, "on"),
    eq: readFlag(item, "eq"),
    lv: readNum(item, "lv"),
  };
};

const readArcana = (value: unknown): Hades2Arcana => {
  const source = asRaw(value);
  return {
    cards: mapRecords(source.cards, readCard),
    grasp: readNum(source, "grasp"),
    used: readNum(source, "used"),
  };
};

const readAspect = (item: Raw): Hades2Aspect | null => {
  const id = readId(item, "id");
  if (!id) return null;
  return {
    id,
    lv: readNum(item, "lv"),
    uses: readNum(item, "uses"),
    clears: readNum(item, "clears"),
  };
};

const readArm = (item: Raw): Hades2Arm | null => {
  const id = readId(item, "id");
  if (!id) return null;
  return {
    id,
    on: readFlag(item, "on"),
    runs: readNum(item, "runs"),
    clears: readNum(item, "clears"),
    kills: readNum(item, "kills"),
    fastest: readRouteValues(item.fastest),
    fear: readRouteValues(item.fear),
    aspects: mapRecords(item.aspects, readAspect),
  };
};

const readKeepsake = (item: Raw): Hades2Keepsake | null => {
  const id = readId(item, "id");
  if (!id) return null;
  return {
    id,
    on: readFlag(item, "on"),
    lv: readNum(item, "lv"),
    n: readNum(item, "n"),
    uses: readNum(item, "uses"),
  };
};

const readKeepsakes = (value: unknown): Hades2Keepsakes => {
  const source = asRaw(value);
  return {
    items: mapRecords(source.items, readKeepsake),
    equipped: readId(source, "equipped") || null,
  };
};

const readNumberMap = (value: unknown): Record<string, number> => {
  const out: Record<string, number> = {};
  for (const [key, entry] of Object.entries(asRaw(value))) {
    if (isSafeId(key) && typeof entry === "number" && Number.isFinite(entry)) {
      out[key] = entry;
    }
  }
  return out;
};

const readFamiliar = (item: Raw): Hades2Familiar | null => {
  const id = readId(item, "id");
  if (!id) return null;
  return {
    id,
    on: readFlag(item, "on"),
    stats: readNumberMap(item.stats),
    ups: readNum(item, "ups"),
  };
};

const readCostumes = (value: unknown): Record<string, string> => {
  const out: Record<string, string> = {};
  for (const [key, entry] of Object.entries(asRaw(value))) {
    if (isSafeId(key) && isSafeId(entry)) out[key] = entry;
  }
  return out;
};

const readFamiliars = (value: unknown): Hades2Familiars => {
  const source = asRaw(value);
  return {
    items: mapRecords(source.items, readFamiliar),
    equipped: readId(source, "equipped") || null,
    costumes: readCostumes(source.costumes),
  };
};

const readGods = (value: unknown): Record<string, number> => {
  const source = asRaw(value);
  return Object.fromEntries(GODLIST.map((id) => [id, readNum(source, id)]));
};

const readGodBoon = (item: Raw): Hades2GodBoon | null => {
  const id = readId(item, "id");
  return id ? { id, n: readNum(item, "n") } : null;
};

const readGodBoons = (value: unknown): Record<string, Hades2GodBoon[]> => {
  const source = asRaw(value);
  return Object.fromEntries(
    GODLIST.map((id) => [id, mapRecords(source[id], readGodBoon)])
  );
};

const readGather = (value: unknown): Hades2Gather => {
  const source = asRaw(value);
  return {
    harvest: readNum(source, "HarvestSuccesses"),
    shovel: readNum(source, "ShovelSuccesses"),
    pickaxe: readNum(source, "PickaxeSuccesses"),
    fishing: readNum(source, "FishingSuccesses"),
    exorcism: readNum(source, "ExorcismSuccesses"),
    fishKinds: readNum(source, "fishKinds"),
  };
};

const readRecords = (value: unknown): Hades2Records => {
  const source = asRaw(value);
  return { kills: readNum(source, "kills"), quests: readNum(source, "quests") };
};

export const buildHades2Data = (data: Raw): Hades2Data => ({
  profile: readProfile(data.profile),
  routes: readRoutes(data.routes),
  last: readNight(data.last),
  arcana: readArcana(data.arcana),
  arms: mapRecords(data.arms, readArm),
  keepsakes: readKeepsakes(data.keepsakes),
  familiars: readFamiliars(data.familiars),
  gods: readGods(data.gods),
  godBoons: readGodBoons(data.godBoons),
  gather: readGather(data.gather),
  records: readRecords(data.records),
  rank: readNum(data, "rank"),
  badge: readId(data, "badge") || null,
});
