import { createGameText } from "../slot-game/game-text";
import { isRecord } from "../slot-game/slot-section";

export type SpriteRect = readonly [
  atlas: number | string,
  x: number,
  y: number,
  w: number,
  h: number,
];

export type PersonaRect = readonly [
  atlas: number,
  x: number,
  y: number,
  w: number,
  h: number,
  sheetW: number,
  sheetH: number,
];

export type Palace = readonly [
  id: string,
  ruler: string,
  sin: string,
  sinPt: string,
  startMonth: number,
  startDay: number,
  endMonth: number,
  endDay: number,
];

export type DayRow = readonly [
  kind: number,
  morning: string,
  day: string,
  night: string,
];

export type Star = readonly [
  x: number,
  y: number,
  isGray: number,
  size: number,
  angle: number,
  bands: number,
];

type HudOffset = readonly number[];

export type PageShape = readonly [
  outline: readonly number[],
  line: readonly number[],
];

export interface GameTable {
  sprites: Record<string, SpriteRect>;
  names: Record<string, string>;
  help: Record<string, string>;
  abilities: Record<string, readonly [name: string, note: string]>;
  awards: readonly string[];
  conditions: readonly string[];
  elements: Record<string, string>;
  reread: string;
  hud?: Record<string, HudOffset>;
  phrases: {
    takeYourTime: string;
    final: string;
    sinner: string;
    signature: string;
    heart: string;
    deadlines: Record<string, string>;
  };
}

export interface Persona5RoyalNames {
  sprites: Record<string, SpriteRect>;
  personas: Record<string, PersonaRect>;
  locations: Record<string, string>;
  stars: readonly Star[];
  days: readonly DayRow[];
  holidays: readonly string[];
  palaces: readonly Palace[];
  who: Record<string, string>;
  abilities: Record<string, readonly (readonly [rank: number, id: number])[]>;
  codenames: Record<string, string>;
  titles: Record<string, readonly string[]>;
  elements: Record<string, string>;
  compendium: number;
  hud: {
    offsets: Record<string, HudOffset>;
    scale: number;
    weekdayX: Record<string, number>;
    time: Record<string, readonly [x: number, y: number]>;
  };
  shapes: {
    pages: Record<string, PageShape>;
    holes: string;
    savesBack: readonly (readonly [fill: string, path: string])[];
    savesFront: readonly (readonly [fill: string, path: string])[];
    tabs: readonly (readonly [x: number, y: number, points: string])[];
    highlight: readonly string[];
  };
  awards: {
    groups: readonly (readonly number[])[];
    goals: readonly number[];
    medals: readonly number[];
  };
  en: GameTable;
  pt: GameTable;
}

const EMPTY_TABLE: GameTable = {
  sprites: {},
  names: {},
  help: {},
  abilities: {},
  awards: [],
  conditions: [],
  elements: {},
  reread: "",
  phrases: {
    takeYourTime: "",
    final: "",
    sinner: "",
    signature: "",
    heart: "",
    deadlines: {},
  },
};

const EMPTY: Persona5RoyalNames = {
  sprites: {},
  personas: {},
  locations: {},
  stars: [],
  days: [],
  holidays: [],
  palaces: [],
  who: {},
  abilities: {},
  codenames: {},
  titles: {},
  elements: {},
  compendium: 0,
  hud: { offsets: {}, scale: 1, weekdayX: {}, time: {} },
  shapes: {
    pages: {},
    holes: "",
    savesBack: [],
    savesFront: [],
    tabs: [],
    highlight: [],
  },
  awards: { groups: [], goals: [], medals: [] },
  en: EMPTY_TABLE,
  pt: EMPTY_TABLE,
};

const hasTables = (value: unknown, model: object): boolean =>
  isRecord(value) &&
  Object.entries(model).every(([key, table]) =>
    Array.isArray(table) || typeof table !== "object"
      ? typeof value[key] === typeof table &&
        Array.isArray(value[key]) === Array.isArray(table)
      : isRecord(value[key])
  );

const isNames = (value: unknown): value is Persona5RoyalNames =>
  hasTables(value, EMPTY) &&
  isRecord(value) &&
  hasTables(value.en, EMPTY_TABLE) &&
  hasTables(value.pt, EMPTY_TABLE);

export const hasNames = (names: Persona5RoyalNames) => names.palaces.length > 0;

export const usePersona5RoyalNames = createGameText(EMPTY, isNames);
