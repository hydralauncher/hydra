import { isRecord } from "../slot-game/slot-section";
import {
  mapRecords,
  readFlag,
  readNum,
  readOptionalNum,
  readRecords,
  type Raw,
} from "../slot-game/raw-read";
import type { GameFiles } from "../game-engine/game-files";
import { readText, titleCase } from "../game-engine/save-text";
import type {
  Persona5RoyalData,
  Persona5RoyalTables,
  PersonaCard,
  SaveRow,
} from "./persona-5-royal-types";

const DAY_OFF_TIME = "Daytime";
const SAVE_SLOTS = 16;
const PERSONA_STATS = 5;
const FAITH_AS_SUMIRE_RANK = 5;
const HOLIDAYS = new Set([
  "4/29",
  "5/3",
  "5/4",
  "5/5",
  "7/18",
  "8/11",
  "9/19",
  "9/22",
  "10/10",
  "11/3",
  "11/23",
  "12/23",
  "2/11",
  "3/20",
]);

const TIMES: Record<string, string> = {
  early_morning: "Early Morning",
  morning: "Morning",
  lunchtime: "Lunchtime",
  afternoon: "Afternoon",
  after_school: "After School",
  evening: "Evening",
  late_night: "Late Night",
};

const DIFFICULTIES: Record<string, string> = {
  safe: "Safety",
  easy: "Easy",
  normal: "Normal",
  hard: "Hard",
  merciless: "Merciless",
};

const CATEGORIES: Record<string, string> = {
  consumable: "consumable",
  skill_card: "skillcard",
  treasure: "treasure",
  key_item: "key",
  tool: "tool",
  outfit: "outfit",
  accessory: "accessory",
  armor: "armor",
  melee: "melee",
  ranged: "ranged",
};

const SOCIAL_STATS = [
  "Knowledge",
  "Charm",
  "Proficiency",
  "Guts",
  "Kindness",
] as const;

const PARTY = [
  "Joker",
  "Ryuji",
  "Morgana",
  "Ann",
  "Yusuke",
  "Makoto",
  "Haru",
  "Futaba",
  "Akechi",
  "Kasumi",
] as const;

const OUTFIT_OWNERS = [
  "Joker",
  "Ryuji",
  "Ann",
  "Yusuke",
  "Makoto",
  "Haru",
  "Akechi",
  "Kasumi",
  "Futaba",
  "Morgana",
] as const;

const isDayOff = (month: number, day: number, weekday: string) => {
  if (weekday === "Sun" || HOLIDAYS.has(`${month}/${day}`)) return true;
  if (month === 8 || (month === 7 && day >= 25)) return true;
  return (month === 12 && day >= 25) || (month === 1 && day <= 9);
};

const readDate = (value: unknown) => {
  const date = isRecord(value) ? value : {};
  const month = Math.min(12, Math.max(1, readNum(date, "month", 4)));
  const day = Math.min(31, Math.max(1, readNum(date, "day", 9)));
  const weekday = titleCase(readText(date, "weekday")).slice(0, 3) || "Sat";
  const time = TIMES[readText(date, "timeOfDay")] ?? DAY_OFF_TIME;
  return {
    month,
    day,
    weekday,
    time:
      time === "Afternoon" && isDayOff(month, day, weekday)
        ? DAY_OFF_TIME
        : time,
  };
};

const readPersona =
  (elements: Record<string, number>) =>
  (persona: Raw): PersonaCard => {
    const stats: unknown[] = Array.isArray(persona.stats) ? persona.stats : [];
    return {
      id: readNum(persona, "id"),
      name: readText(persona, "name"),
      lv: readNum(persona, "level"),
      trait: readText(persona, "trait"),
      exp: readNum(persona, "experience"),
      skills: mapRecords(persona.skills, (skill) => {
        const name = readText(skill, "name");
        return name
          ? { name, el: elements[String(readNum(skill, "id"))] ?? 255 }
          : null;
      }),
      stats: Array.from({ length: PERSONA_STATS }, (_, index) =>
        readNum({ value: stats[index] }, "value")
      ),
    };
  };

const readSocial = (value: unknown) => {
  const rows = new Map(
    readRecords(value).map((row) => [titleCase(readText(row, "stat")), row])
  );
  return Object.fromEntries(
    SOCIAL_STATS.map((stat) => {
      const row = rows.get(stat) ?? {};
      return [
        stat,
        {
          pts: readNum(row, "points"),
          rank: Math.min(5, Math.max(1, readNum(row, "rank", 1))),
          next: readOptionalNum(row, "nextRankAt") || null,
        },
      ];
    })
  );
};

const readSaveRow = (slot: Raw): SaveRow => {
  const { month, day, weekday, time } = readDate(slot.date);
  return {
    slot: readNum(slot, "slot"),
    m: month,
    d: day,
    wd: weekday,
    t: time,
    loc: readText(slot, "location"),
    lv: readNum(slot, "level", 1),
    sec: readNum(slot, "playTimeSeconds"),
    conf: readNum(slot, "confidants"),
    party: readNum(slot, "thieves"),
    money: readNum(slot, "money"),
    diff: DIFFICULTIES[readText(slot, "difficulty")] ?? "Normal",
    cycle: readNum(slot, "newGamePlus"),
    first: readText(slot, "firstName"),
  };
};

const readTopItems = (data: Raw) => {
  const top: Record<string, unknown> = Object.fromEntries(
    Object.values(CATEGORIES).map((category) => [category, []])
  );
  for (const row of readRecords(data.categories)) {
    const category = CATEGORIES[readText(row, "category")];
    if (!category) continue;
    top[category] = mapRecords(row.top, (item) => {
      const name = readText(item, "name");
      return name ? [name, readNum(item, "count")] : null;
    });
  }
  const outfits = isRecord(data.outfits) ? data.outfits : {};
  top.of = Object.fromEntries(
    OUTFIT_OWNERS.filter(
      (name) => readNum(outfits, name.toLowerCase()) > 0
    ).map((name) => [name, readNum(outfits, name.toLowerCase())])
  );
  return top;
};

const readAwards = (value: unknown, count: number) => {
  if (!Array.isArray(value)) return undefined;
  const progress = Array.from({ length: count }, () => 0);
  for (const award of readRecords(value)) {
    const id = readNum(award, "id", -1);
    if (id >= 0 && id < count) progress[id] = readNum(award, "progress");
  }
  return progress;
};

const readTables = (files: GameFiles): Persona5RoyalTables => {
  const names = Object.keys(files).find((name) => name.startsWith("names/"));
  return {
    ...(files.tables as Persona5RoyalTables),
    names: files[names ?? "names/en"] as Persona5RoyalTables["names"],
    places: files.places as Persona5RoyalTables["places"],
    portraits: files.portraits as Persona5RoyalTables["portraits"],
  };
};

export function readPersona5Royal(
  data: Raw,
  files: GameFiles
): Persona5RoyalData {
  const tables = readTables(files);
  const { month, day, weekday, time } = readDate(data.date);
  const persona = readPersona(tables.el ?? {});
  const rows = readRecords(data.slots).map(readSaveRow);
  const slots: unknown[] = Array.from({ length: SAVE_SLOTS }, () => null);
  for (const row of rows) {
    if (row.slot < 1 || row.slot > SAVE_SLOTS) continue;
    slots[row.slot - 1] = [
      row.m,
      row.d,
      row.wd,
      row.t,
      row.loc,
      row.lv,
      row.sec,
      row.diff,
      row.cycle,
      row.first,
    ];
  }
  const last = slots.findLastIndex(Boolean);
  const first = readText(data, "firstName");
  const save = {
    name: `${first} ${readText(data, "lastName")}`.trim(),
    first,
    group: readText(data, "teamName"),
    seconds: readNum(data, "playTimeSeconds"),
    month,
    dom: day,
    wday: weekday,
    timeName: time,
    location: readText(data, "location"),
    cycle: readNum(data, "newGamePlus"),
    diff: DIFFICULTIES[readText(data, "difficulty")] ?? "Normal",
    level: readNum(data, "level", 1),
    clear: readFlag(data, "cleared") ? 1 : 0,
    money: readNum(data, "money"),
    social: readSocial(data.stats),
    confidants: mapRecords(data.confidants, (bond) => {
      const arcana = readText(bond, "arcana");
      const rank = Math.min(10, Math.max(1, readNum(bond, "rank", 1)));
      if (!tables.who[arcana]) return null;
      return {
        id: readNum(bond, "id"),
        arcana,
        rank,
        points: readNum(bond, "points"),
        romance: readFlag(bond, "romance"),
        sumire: arcana === "Faith" && rank > FAITH_AS_SUMIRE_RANK,
      };
    }),
    party: mapRecords(data.thieves, (member) => {
      const name = titleCase(readText(member, "member"));
      if (!(PARTY as readonly string[]).includes(name)) return null;
      return {
        name,
        joined: true,
        lv: readNum(member, "level", 1),
        hp: readNum(member, "hp"),
        sp: readNum(member, "sp"),
        persona: isRecord(member.persona) ? persona(member.persona) : null,
      };
    }),
    stock: mapRecords(data.personas, persona),
    comp: Math.min(tables.compTot, readNum(data, "registered")),
    inv: Object.fromEntries(
      readRecords(data.categories).flatMap((row) => {
        const category = CATEGORIES[readText(row, "category")];
        return category
          ? [[category, [readNum(row, "distinct"), readNum(row, "total")]]]
          : [];
      })
    ),
    journey: [...rows].sort(
      (a, b) =>
        a.cycle - b.cycle ||
        ((a.m + 8) % 12) - ((b.m + 8) % 12) ||
        a.d - b.d ||
        a.sec - b.sec
    ),
  };
  return {
    ...tables,
    saves: { save },
    slots: { save: slots.slice(0, last + 1) },
    ex: { ...tables.ex, top: { save: readTopItems(data) } },
    aw: {
      ...tables.aw,
      p: { save: readAwards(data.awards, tables.aw.g.length) },
    },
  };
}
