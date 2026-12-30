import type { GameFiles } from "../game-engine/game-files";
import { cleanText, readText, titleCase } from "../game-engine/save-text";
import {
  mapRecords,
  readFlag,
  readNum,
  readOptionalNum,
  readRecords,
  type Raw,
} from "../slot-game/raw-read";
import { isRecord } from "../slot-game/slot-section";
import { P3R_AIGIS } from "./p3r-types";
import type { P3RData, P3RTables, SaveRow } from "./p3r-types";

const SAVE_SLOTS = 20;
const COMPENDIUM_TOTAL = 194;
const PARTY_ROWS = 5;
const MAX_SOCIAL_RANK = 6;
const SOCIAL_STATS = ["Academics", "Charm", "Courage"] as const;
const STATS = ["strength", "magic", "endurance", "agility", "luck"] as const;
const RECORDS = [
  "highestFloor",
  "enemiesDefeated",
  "allOutAttacks",
  "advantageBattles",
  "chestsOpened",
  "shuffleArcanaCards",
] as const;
const DIFFICULTIES = ["peaceful", "easy", "normal", "hard", "merciless"];
const WEEKDAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

const TIMES: Record<string, { key: string; sprite: number }> = {
  early_morning: { key: "em", sprite: 101 },
  morning: { key: "mo", sprite: 102 },
  noon: { key: "lt", sprite: 103 },
  am: { key: "dt", sprite: 106 },
  pm: { key: "af", sprite: 104 },
  after_school: { key: "as", sprite: 105 },
  night: { key: "ev", sprite: 107 },
  dark_hour: { key: "dh", sprite: 108 },
  midnight: { key: "ln", sprite: 109 },
};

const CATEGORIES: Record<string, string> = {
  consumable: "Items",
  costume: "Costumes",
  material: "Materials",
  skill_card: "Skill Cards",
  accessory: "Accessories",
  key_item: "Event Items",
  weapon: "Weapons",
  armor: "Armor",
  footwear: "Footwear",
};

interface Member {
  id: number;
  name: string;
  joins: readonly [month: number, day: number];
}

const MEMBERS: Record<string, Member> = {
  protagonist: { id: 1, name: "Protagonist", joins: [4, 6] },
  yukari: { id: 2, name: "Yukari", joins: [4, 20] },
  junpei: { id: 3, name: "Junpei", joins: [4, 21] },
  akihiko: { id: 4, name: "Akihiko", joins: [5, 9] },
  mitsuru: { id: 5, name: "Mitsuru", joins: [6, 11] },
  fuuka: { id: 6, name: "Fuuka", joins: [6, 11] },
  aigis: { id: 7, name: "Aigis", joins: [7, 21] },
  koromaru: { id: 8, name: "Koromaru", joins: [8, 8] },
  ken: { id: 9, name: "Ken", joins: [8, 28] },
  shinjiro: { id: 10, name: "Shinjiro", joins: [9, 2] },
  metis: { id: 11, name: "Metis", joins: [4, 6] },
  aigisEpisode: { id: 12, name: "Aigis", joins: [4, 6] },
};

const FRONT_ROLES = new Set<unknown>(["leader", "party"]);
const SHINJIRO_LEAVES = [10, 4] as const;
const MITSURU_STARTS_SUPPORT = [4, 20] as const;

const dayOrder = (month: number, day: number) =>
  (month >= 4 ? month - 4 : month + 8) * 40 + day;

const shortArcana = (value: string) => value.split(" ")[0];

const readDate = (value: unknown) => {
  const date = isRecord(value) ? value : {};
  const month = Math.min(12, Math.max(1, readNum(date, "month", 4)));
  return {
    month,
    day: Math.min(31, Math.max(1, readNum(date, "day", 6))),
    year: month >= 4 ? 2009 : 2010,
    week: titleCase(readText(date, "weekday")).slice(0, 3),
    time: TIMES[readText(date, "timeOfDay")],
  };
};

const readStats = (value: unknown) => {
  const stats = isRecord(value) ? value : {};
  return STATS.map((stat) => readNum(stats, stat));
};

const readSkills = (value: unknown) =>
  mapRecords(value, (skill) => readText(skill, "name") || null);

const readArcana = (value: unknown) =>
  (Array.isArray(value) ? value : []).flatMap((item) => {
    const arcana = shortArcana(cleanText(item));
    return arcana ? [arcana] : [];
  });

const readName = (source: Raw) => {
  const name = isRecord(source.name) ? source.name : {};
  return { first: readText(name, "first"), last: readText(name, "last") };
};

const readDifficulty = (source: Raw, isEpisode: boolean) => {
  const difficulty = readText(source, "difficulty");
  if (isEpisode && difficulty === "merciless") return "Heartless";
  return DIFFICULTIES.includes(difficulty) ? titleCase(difficulty) : "Normal";
};

const readParty = (data: Raw, isEpisode: boolean, tables: P3RTables) => {
  const { month, day } = readDate(data.date);
  const now = dayOrder(month, day);
  const hasEveryone = isEpisode || readFlag(data, "cleared");
  const hasJoined = (key: string) => {
    if (hasEveryone) return true;
    if (key === "shinjiro" && now > dayOrder(...SHINJIRO_LEAVES)) return false;
    return now >= dayOrder(...MEMBERS[key].joins);
  };
  const members = new Map(
    readRecords(data.members).flatMap((member) => {
      const key = readText(member, "member");
      return Object.hasOwn(MEMBERS, key) ? [[key, member]] : [];
    })
  );
  const active = [...members]
    .filter(([, { role }]) => FRONT_ROLES.has(role))
    .map(([key]) => key);
  const hasSupport = now >= dayOrder(...MITSURU_STARTS_SUPPORT);
  const early = hasSupport ? "mitsuru" : "";
  const support = hasJoined("fuuka") ? "fuuka" : early;
  const reserve = [...members.keys()].filter(
    (key) => key !== support && !active.includes(key) && hasJoined(key)
  );
  const roles = [
    ...active.map((key, index) => ({
      key,
      role: index === 0 ? "leader" : "party",
    })),
    ...(members.has(support) && !active.includes(support)
      ? [{ key: support, role: "navi" }]
      : []),
    ...reserve.map((key) => ({ key, role: "reserve" })),
  ];
  return roles.slice(0, PARTY_ROWS).map(({ key, role }) => {
    const member = members.get(key) ?? {};
    const persona = isRecord(member.persona) ? member.persona : {};
    const name = readText(persona, "name");
    const isSupport = role === "navi";
    return {
      id: MEMBERS[key].id,
      name: MEMBERS[key].name,
      role,
      lv: readNum(member, "level", 1),
      hp: isSupport ? null : readNum(member, "hp"),
      sp: isSupport ? null : readNum(member, "sp"),
      p: name || null,
      a: shortArcana(readText(persona, "arcana")),
      pl: readNum(persona, "level", 1),
      af: tables.af[name] ?? null,
      sk: readSkills(persona.skills).map((skill) => [
        skill,
        tables.ic[skill] ?? "",
      ]),
      st: readStats(persona.stats),
      wp: readText(member, "weapon"),
    };
  });
};

const readSaveRow = (slot: Raw, isEpisode: boolean): SaveRow => {
  const { month, day, week, time } = readDate(slot.date);
  const difficulty = DIFFICULTIES.indexOf(readText(slot, "difficulty"));
  const location = readText(slot, "location");
  const hasCleared = readFlag(slot, "cleared");
  const isClearData = hasCleared && !location;
  const { first, last } = readName(slot);
  return {
    m: month,
    d: day,
    w: Math.max(0, WEEKDAYS.indexOf(week)),
    z: time?.sprite ?? TIMES.am.sprite,
    a: Math.min(29, Math.max(0, readNum(slot, "moonAge"))),
    lv: readNum(slot, "level", 1),
    df: Math.max(0, difficulty),
    s: readNum(slot, "playtimeSeconds"),
    n: isEpisode ? first : `${first} ${last}`.trim(),
    p: location,
    c: isClearData ? 1 : 0,
    g: hasCleared && !isClearData ? 1 : 0,
    x: isEpisode ? 1 : 0,
  };
};

const readSaveRows = (value: unknown, isEpisode: boolean) =>
  Object.fromEntries(
    readRecords(value).flatMap((slot) => {
      const index = readNum(slot, "number");
      return index >= 1 && index <= SAVE_SLOTS
        ? [[index, readSaveRow(slot, isEpisode)]]
        : [];
    })
  );

const readSocial = (value: unknown) => {
  const rows = new Map(
    readRecords(value).map((row) => [titleCase(readText(row, "stat")), row])
  );
  return SOCIAL_STATS.map((name) => {
    const row = rows.get(name) ?? {};
    return {
      name,
      pts: readNum(row, "points"),
      lv: Math.min(MAX_SOCIAL_RANK, Math.max(1, readNum(row, "rank", 1))),
      rank: readText(row, "title"),
    };
  });
};

const readBag = (value: unknown) =>
  mapRecords(value, (row) => {
    const category = CATEGORIES[readText(row, "category")];
    if (!category || !readNum(row, "total")) return null;
    const items = mapRecords(row.items, (item) => {
      const name = readText(item, "name");
      return name ? [name, readNum(item, "count")] : null;
    });
    return [
      category,
      readNum(row, "total"),
      items,
      items.length + readNum(row, "more"),
    ];
  });

const mergeFiles = (files: GameFiles): P3RTables => {
  const parts = Object.values(files) as P3RTables[];
  return {
    ...(Object.assign({}, ...parts) as P3RTables),
    z: Object.assign({}, ...parts.map((part) => part.z)),
  };
};

export function readP3R(data: Raw, files: GameFiles): P3RData {
  const tables = mergeFiles(files);
  const isEpisode = data.story === P3R_AIGIS;
  const { month, day, year, week, time } = readDate(data.date);
  const { first, last } = readName(data);
  const links = new Map(
    readRecords(data.links).map((link) => [
      shortArcana(readText(link, "arcana")),
      link,
    ])
  );
  const save = {
    ax: isEpisode ? 1 : 0,
    first: isEpisode ? "Aigis" : first,
    last: isEpisode ? "" : last,
    lv: readNum(data, "level", 1),
    diff: readDifficulty(data, isEpisode),
    money: readNum(data, "money"),
    seconds: readNum(data, "playtimeSeconds"),
    month,
    day,
    year,
    week,
    tz: time?.key,
    age: isEpisode ? null : readOptionalNum(data, "moonAge"),
    fin: readFlag(data, "cleared") ? 1 : 0,
    links: tables.arc.map((arcana, num) => {
      const link = links.get(arcana) ?? {};
      return {
        arcana,
        num,
        name: readText(link, "name"),
        rank: Math.min(10, Math.max(0, readNum(link, "rank"))),
        lover: readFlag(link, "romance"),
      };
    }),
    stock: mapRecords(data.stock, (persona) => {
      const name = readText(persona, "name");
      const skills = readSkills(persona.skills);
      if (!name) return null;
      return {
        name,
        eq: readFlag(persona, "equipped") ? 1 : 0,
        arcana: shortArcana(readText(persona, "arcana")),
        lv: readNum(persona, "level", 1),
        af: tables.af[name] ?? null,
        skills,
        sk: skills.map((skill) => tables.ic[skill] ?? ""),
        stats: readStats(persona.stats),
      };
    }),
    inv: readBag(data.categories),
    comp: Math.min(COMPENDIUM_TOTAL, readNum(data, "registered")),
    compTotal: COMPENDIUM_TOTAL,
    arcana: readArcana(data.arcana),
    party: readParty(data, isEpisode, tables),
    social: readSocial(data.stats),
  };
  const records = RECORDS.map((record) => readNum(data, record));
  return {
    ...tables,
    saves: { save },
    sv: { ...tables.sv, sv: { save: readSaveRows(data.saves, isEpisode) } },
    z: {
      ...tables.z,
      s: {
        save: {
          t: readNum(data, "total"),
          c: readNum(data, "completed"),
          l: mapRecords(data.requests, (request) => {
            const number = readNum(request, "number");
            const board = (isEpisode ? tables.z.qx : tables.z.q) as
              | Record<string, unknown>
              | undefined;
            if (!board?.[number]) return null;
            const isDone = readText(request, "status") === "completed";
            return [number, isDone ? "c" : "i"];
          }),
          r: isEpisode ? [...records, readNum(data, "personasFused")] : records,
        },
      },
    },
  };
}
