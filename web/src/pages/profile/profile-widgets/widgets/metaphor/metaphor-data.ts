import type { GameFiles } from "../game-engine/game-files";
import { readText, titleCase } from "../game-engine/save-text";
import {
  mapRecords,
  readNum,
  readOptionalNum,
  readRecords,
  type Raw,
} from "../slot-game/raw-read";
import { isRecord } from "../slot-game/slot-section";
import type {
  MetaphorData,
  MetaphorTables,
  QuestInfo,
  SaveRow,
} from "./metaphor-types";

const SAVE_SLOTS = 21;
const MAX_VIRTUE_RANK = 5;
const MAX_BOND_RANK = 8;
const CLEAR_DATA_PLACE = "clear";
const EMBLEMS = 58;
const WEEKDAYS = [
  "flamesday",
  "watersday",
  "arboursday",
  "metalsday",
  "idlesday",
];
const TIMES = [
  "daybreak",
  "early_morning",
  "morning",
  "afternoon",
  "evening",
  "night",
  "late_night",
];
const TIME_WEATHER = [0, 0, 0, 1, 2, 2, 2];
const DAILY_WEATHERS = 3;
const DIFFICULTIES = ["storyteller", "easy", "normal", "hard", "regicide"];
const NORMAL = DIFFICULTIES.indexOf("normal");
const VIRTUES = ["courage", "wisdom", "tolerance", "eloquence", "imagination"];
const STATS = ["strength", "magic", "endurance", "agility", "luck"] as const;
const EQUIPMENT = ["weapon", "armor", "subArmor", "accessory"] as const;
const QUEST_STATUSES = [
  "in_progress",
  "ready_to_report",
  "completed",
  "skipped",
];
const MILESTONES = [
  "debatesWon",
  "gauntletDuelsWon",
  "coliseumRanks",
  "relicsFound",
] as const;
const COUNTS = [
  "enemiesDefeated",
  "weaknessesExploited",
  "oneTurnKills",
  "ailmentsInflicted",
  "bountiesDefeated",
  "elementaDefeated",
  "synthesisSkillsUsed",
  "pinchesOvercome",
  "knockoutsSuffered",
] as const;

const MEMBERS: Record<string, { id: number; name: string }> = {
  protagonist: { id: 1, name: "Protagonist" },
  strohl: { id: 2, name: "Strohl" },
  hulkenberg: { id: 3, name: "Hulkenberg" },
  heismay: { id: 4, name: "Heismay" },
  junah: { id: 5, name: "Junah" },
  eupha: { id: 6, name: "Eupha" },
  basilio: { id: 8, name: "Basilio" },
};

const CLEAR_DATE = { month: 10, dom: 26, wday: 1, day: 146 };

const NAVIGATOR = "Gallica";

const asRecord = (value: unknown): Raw => (isRecord(value) ? value : {});

const clamp = (value: number, low: number, high: number) =>
  Math.max(low, Math.min(high, value));

const readDate = (source: Raw) => {
  const month = readOptionalNum(source, "month");
  if (month === null) return { ...CLEAR_DATE, phase: -1, isClear: true };
  return {
    month: clamp(month, 1, 12),
    dom: clamp(readNum(source, "day", 1), 1, 31),
    wday: Math.max(0, WEEKDAYS.indexOf(readText(source, "weekday"))),
    day: readNum(source, "dayIndex"),
    phase: TIMES.indexOf(readText(source, "timeOfDay")),
    isClear: false,
  };
};

const readWeather = (value: unknown, data: Raw) => {
  const { day, phase, isClear } = readDate(data);
  const weather = asRecord(value);
  const region = asRecord(weather.regions)[readText(data, "location")];
  const [skies, temperatures] = (asRecord(weather.days)[String(region)] ??
    []) as [string?, number[]?];
  const index = day * DAILY_WEATHERS + (TIME_WEATHER[phase] ?? 0);
  const temperature = temperatures?.[index];
  if (isClear || !skies || temperature === undefined) return null;
  return [Number(skies[index]), temperature];
};

const readDifficulty = (source: Raw) => {
  const difficulty = DIFFICULTIES.indexOf(readText(source, "difficulty"));
  return difficulty < 0 ? NORMAL : difficulty;
};

const readStats = (value: unknown) =>
  STATS.map((stat) => readNum(asRecord(value), stat));

const readArchetype = (value: unknown, tables: MetaphorTables) => {
  const id = readNum(asRecord(value), "id");
  const isKnown = id >= 1 && id <= EMBLEMS && Boolean(tables.arch[id]);
  return isKnown ? id : 0;
};

const readMember = (member: Raw, tables: MetaphorTables) => {
  const person = MEMBERS[readText(member, "member")];
  if (!person) return null;
  const current = readArchetype(member.archetype, tables);
  const equipment = asRecord(member.equipment);
  return {
    ...person,
    lv: readNum(member, "level", 1),
    hp: readNum(member, "hp"),
    hpMax: readNum(member, "maxHp"),
    mp: readNum(member, "mp"),
    mpMax: readNum(member, "maxMp"),
    cur: current,
    curName: tables.arch[current] ?? null,
    arch: current
      ? [[current, readNum(asRecord(member.archetype), "rank")]]
      : [],
    equip: EQUIPMENT.map((slot) => readText(equipment, slot) || null),
    stats: isRecord(member.stats) ? readStats(member.stats) : null,
  };
};

const heroRow = (data: Raw): Raw => {
  const equipped = readNum(data, "equipped");
  const archetype =
    data.archetype ??
    readRecords(data.archetypes).find((row) => readNum(row, "id") === equipped);
  return { ...data, member: "protagonist", archetype, equipment: data };
};

const readPartyRows = (data: Raw) =>
  Array.isArray(data.members) ? data.members : [heroRow(data)];

const readVirtues = (value: unknown, tables: MetaphorTables) => {
  const rows = new Map(
    readRecords(value).map((row) => [readText(row, "virtue"), row])
  );
  return VIRTUES.map((virtue, index) => {
    const row = rows.get(virtue) ?? {};
    const level = clamp(readNum(row, "rank", 1), 1, MAX_VIRTUE_RANK);
    return {
      name: titleCase(virtue),
      pts: readNum(row, "points"),
      lv: level,
      title: readText(row, "title"),
      next:
        readOptionalNum(row, "nextRankAt") ?? tables.thr[index][level] ?? null,
    };
  });
};

const readFollowers = (value: unknown, tables: MetaphorTables) => {
  const ranks = new Map(
    readRecords(value).map((row) => [
      readText(row, "name"),
      readNum(row, "rank"),
    ])
  );
  return tables.followers.map((follower) => ({
    ...follower,
    rank: clamp(ranks.get(follower.name) ?? 0, 0, MAX_BOND_RANK),
  }));
};

const readBag = (value: unknown) =>
  mapRecords(value, (row) => {
    const category = readText(row, "category");
    const total = readNum(row, "total");
    if (!category || !total) return null;
    const items = mapRecords(row.items, (item) => {
      const name = readText(item, "name");
      return name ? [name, readNum(item, "count")] : null;
    });
    return [category, total, items, readNum(row, "distinct")];
  });

const readSaveRow = (slot: Raw): SaveRow => {
  const { month, dom, wday, phase, isClear } = readDate(slot);
  return {
    m: isClear ? 0 : month,
    d: dom,
    w: wday,
    z: Math.max(0, phase),
    s: readNum(slot, "playTimeSeconds"),
    n: readText(slot, "name"),
    lv: readNum(slot, "level", 1),
    df: readDifficulty(slot),
    p: isClear ? CLEAR_DATA_PLACE : readText(slot, "location"),
  };
};

const readSaveRows = (value: unknown) =>
  Object.fromEntries(
    readRecords(value).flatMap((slot) => {
      const index = readNum(slot, "slot");
      return index >= 0 && index < SAVE_SLOTS
        ? [[index, readSaveRow(slot)]]
        : [];
    })
  );

const questEntry = (quest: QuestInfo, status: number, step: number) => {
  const entries = Object.keys(quest.t).map(Number);
  const failure = quest.f ? entries.pop() : undefined;
  const last = entries.at(-1) ?? 0;
  if (QUEST_STATUSES[status] === "completed") return last;
  if (QUEST_STATUSES[status] === "skipped" && failure !== undefined) {
    return failure;
  }
  if (QUEST_STATUSES[status] === "ready_to_report") {
    return entries.at(-2) ?? last;
  }
  return entries.findLast((entry) => entry <= step) ?? entries[0] ?? last;
};

const readQuests = (value: unknown, quests: Record<string, QuestInfo>) =>
  mapRecords(value, (row) => {
    const id = readNum(row, "id");
    const status = QUEST_STATUSES.indexOf(readText(row, "status"));
    const quest = quests[id];
    if (!quest || status < 0) return null;
    return [
      id,
      status,
      questEntry(quest, status, readNum(row, "step")),
      readNum(row, "acceptedMonth"),
      readNum(row, "acceptedDay"),
    ];
  });

const readMilestone = (value: unknown) =>
  isRecord(value) ? [readNum(value, "done"), readNum(value, "total")] : null;

export function readMetaphor(data: Raw, files: GameFiles): MetaphorData {
  const parts = Object.entries(files);
  const file = (name: string) =>
    asRecord(parts.find(([key]) => key.startsWith(`${name}/`))?.[1]);
  const tables = files.tables as MetaphorTables;
  const words = file("words");
  const equipment = file("equipment");
  const items = file("items");
  const quests = file("quests");
  const enemies = file("enemies");
  const party = mapRecords(readPartyRows(data), (member) =>
    readMember(member, tables)
  );
  const hero = party.find(({ id }) => id === MEMBERS.protagonist.id);
  const weapon = hero?.equip[0] ?? "";
  const slot = readNum(data, "current");
  const defeated = mapRecords(data.enemies, (enemy) => {
    const name =
      readText(enemies, String(readNum(enemy, "id"))) ||
      readText(enemy, "name");
    return name ? [readNum(enemy, "count"), [name]] : null;
  });
  const slots = readSaveRows(data.slots);
  const save = {
    ...readDate(data),
    name: readText(data, "name"),
    lv: hero?.lv ?? 1,
    seconds: readNum(data, "playTimeSeconds"),
    money: readNum(data, "money"),
    mag: readNum(data, "mag"),
    slot,
    virtues: readVirtues(data.virtues, tables),
    followers: readFollowers(
      data.navigator === true ? [{ name: NAVIGATOR, rank: 1 }] : data.followers,
      tables
    ),
    party,
    arch: mapRecords(data.archetypes, (archetype) => {
      const id = readArchetype(archetype, tables);
      if (!id) return null;
      const { arch } = tables;
      return [
        id,
        arch[id],
        readNum(archetype, "rank"),
        readNum(archetype, "experience"),
      ];
    }),
    inv: readBag(data.categories),
    equip: hero?.equip ?? [],
    wicon: tables.wt[weapon],
    stats: hero?.stats ?? STATS.map(() => 0),
  };
  return {
    ...tables,
    ...words,
    gs: {
      ...asRecord(words.gs),
      ...asRecord(equipment.gs),
      ...asRecord(items.gs),
    },
    ih: { ...asRecord(equipment.ih), ...asRecord(items.ih) },
    ef: asRecord(equipment.ef),
    ah: file("archetypes"),
    ...file("followers"),
    saves: { save },
    sv: {
      ...tables.sv,
      tx: words.tx,
      pl: file("places"),
      sv: {
        save: "slots" in data ? slots : { [slot]: readSaveRow(data) },
      },
    },
    qs: {
      s: words.s,
      q: quests.q,
      it: quests.it,
      sv: {
        save: readQuests(
          data.quests,
          asRecord(quests.q) as Record<string, QuestInfo>
        ),
      },
      rr: {
        save: [
          readNum(data, "rank"),
          readNum(data, "previousRank"),
          ...MILESTONES.map((name) => readMilestone(data[name])),
        ],
      },
    },
    wx: { save: readWeather(files.weather, data) },
    bt: {
      save: {
        r: COUNTS.map((count) => (defeated.length ? readNum(data, count) : 0)),
        e: defeated,
        n: readNum(data, "enemyTypes"),
      },
    },
  } as MetaphorData;
}
