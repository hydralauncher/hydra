import { isRecord } from "../slot-game/slot-section";

export type Data = Record<string, unknown>;

export const num = (value: unknown): number | null =>
  typeof value === "number" && Number.isFinite(value) ? value : null;

export const str = (value: unknown): string | null =>
  typeof value === "string" && value !== "" ? value : null;

export const list = (value: unknown): Data[] =>
  Array.isArray(value) ? value.filter(isRecord) : [];

export const ATTRIBUTES = [
  ["body", "ico_body"],
  ["reflexes", "ico_ref"],
  ["technicalAbility", "ico_tech"],
  ["intelligence", "ico_int"],
  ["cool", "ico_cool"],
] as const;

export type AttributeId = (typeof ATTRIBUTES)[number][0];

export interface Attribute {
  id: AttributeId;
  icon: string;
  value: number;
}

export const readAttributes = (value: unknown): Attribute[] =>
  isRecord(value)
    ? ATTRIBUTES.flatMap(([id, icon]) => {
        const found = num(value[id]);
        return found === null ? [] : [{ id, icon, value: found }];
      })
    : [];

const LIFE_PATHS = ["corpo", "nomad", "street_kid"] as const;

export type LifePath = (typeof LIFE_PATHS)[number];

export const readLifePath = (value: unknown): LifePath | null =>
  LIFE_PATHS.find((path) => path === value) ?? null;

export interface Weapon {
  id: string;
  name: string;
  quality: string | null;
  plus: number | null;
  upgrades: number | null;
  iconic: boolean;
  crafted: boolean;
  equipped: boolean;
  mods: string[];
}

export const readWeapons = (value: unknown): Weapon[] =>
  list(value).flatMap((item) => {
    const id = str(item.id);
    const name = str(item.name);
    if (!id || !name) return [];
    return [
      {
        id,
        name,
        quality: str(item.quality),
        plus: num(item.plus),
        upgrades: num(item.upgrades),
        iconic: item.iconic === true,
        crafted: item.crafted === true,
        equipped: item.equipped === true,
        mods: Array.isArray(item.mods)
          ? item.mods.filter((mod): mod is string => typeof mod === "string")
          : [],
      },
    ];
  });

const QUALITIES = ["common", "uncommon", "rare", "epic", "legendary"];

export const tierOf = (quality: string | null): number | null => {
  const index = quality ? QUALITIES.indexOf(quality) : -1;
  return index < 0 ? null : index + 1;
};

export const hoursOf = (seconds: number) => ({
  hours: Math.floor(seconds / 3600),
  minutes: Math.floor((seconds % 3600) / 60),
});

export const clockOf = (seconds: number) => {
  const { hours, minutes } = hoursOf(seconds);
  return `${hours}:${String(minutes).padStart(2, "0")}`;
};

const VEHICLE_KINDS: Record<string, string> = {
  sportbike: "motorbike",
  sport: "sport",
  standard: "standard",
  utility: "utility",
};

const VEHICLE_NOISE = /^(\d*|basic|player|nomad|jackie|valentinos)$/;

export interface Vehicle {
  id: string;
  make: string;
  name: string;
  kind: string;
  isBike: boolean;
}

const titled = (word: string) =>
  word.charAt(0).toLocaleUpperCase() + word.slice(1);

export const readVehicle = (record: string): Vehicle => {
  const [, type = "", ...rest] = record.split("_");
  const family = type.replace(/\d+$/, "");
  const words = rest.filter((word) => !VEHICLE_NOISE.test(word));
  const [make = record, ...model] = words.map(titled);
  return {
    id: record,
    make,
    name: model.join(" ") || make,
    kind: VEHICLE_KINDS[family] ?? "other",
    isBike: family === "sportbike",
  };
};
