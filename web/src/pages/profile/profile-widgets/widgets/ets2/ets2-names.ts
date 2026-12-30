import { createGameText } from "../slot-game/game-text";
import { isRecord } from "../slot-game/slot-section";

export type Localized = Record<"en" | "pt", string>;

export type Ets2CityInfo = [
  name: string,
  x: number,
  y: number,
  country: string,
  rank: number,
  kind: number,
  node: number | null,
];

export interface Ets2Names {
  cities: Record<string, Ets2CityInfo>;
  countries: [code: string, total: number][];
  companies: Record<string, [name: string, logo: string]>;
  ranks: [level: number, title: Localized][];
  skills: [key: string, icon: string, name: Localized, info: Localized][];
  adr: [adrClass: number, name: Localized][];
  adrInfo: Localized;
}

const EMPTY: Ets2Names = {
  cities: {},
  countries: [],
  companies: {},
  ranks: [],
  skills: [],
  adr: [],
  adrInfo: { en: "", pt: "" },
};

const isNames = (value: unknown): value is Ets2Names =>
  isRecord(value) &&
  isRecord(value.cities) &&
  isRecord(value.companies) &&
  isRecord(value.adrInfo) &&
  ["countries", "ranks", "skills", "adr"].every((table) =>
    Array.isArray(value[table])
  );

export const hasNames = (names: Ets2Names) => names.ranks.length > 0;

export const useEts2Names = createGameText(EMPTY, isNames);
