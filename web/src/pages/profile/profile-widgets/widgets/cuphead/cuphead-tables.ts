import type {
  CupheadGrade,
  CupheadLevel,
  CupheadLevels,
} from "./cuphead-types";

export interface CupheadIsle {
  id: string;
  checklist: string;
  world: string;
  bosses: readonly string[];
  runs: readonly string[];
}

export const CUPHEAD_ISLES: readonly CupheadIsle[] = [
  {
    id: "inkwell_isle_1",
    checklist: "CL1",
    world: "W1",
    bosses: [
      "the_root_pack",
      "goopy_le_grande",
      "hilda_berg",
      "cagney_carnation",
      "ribby_and_croaks",
    ],
    runs: ["forest_follies", "treetop_trouble"],
  },
  {
    id: "inkwell_isle_2",
    checklist: "CL2",
    world: "W2",
    bosses: [
      "baroness_von_bon_bon",
      "beppi_the_clown",
      "djimmi_the_great",
      "grim_matchstick",
      "wally_warbles",
    ],
    runs: ["funfair_fever", "funhouse_frazzle"],
  },
  {
    id: "inkwell_isle_3",
    checklist: "CL3",
    world: "W3",
    bosses: [
      "rumor_honeybottoms",
      "captain_brineybeard",
      "sally_stageplay",
      "werner_werman",
      "dr_kahls_robot",
      "cala_maria",
      "phantom_express",
    ],
    runs: ["perilous_piers", "rugged_ridge"],
  },
  {
    id: "inkwell_hell",
    checklist: "CLF",
    world: "W4",
    bosses: ["king_dice", "the_devil"],
    runs: [],
  },
  {
    id: "inkwell_isle_4",
    checklist: "CLD",
    world: "WD",
    bosses: [
      "glumstone_the_giant",
      "moonshine_mob",
      "the_howling_aces",
      "mortimer_freeze",
      "esther_winchester",
      "chef_saltbaker",
    ],
    runs: [],
  },
];

export const CUPHEAD_BASE_ISLES = CUPHEAD_ISLES.slice(0, 4);

export const CUPHEAD_DLC_ISLE = CUPHEAD_ISLES[4];

export const CUPHEAD_MINI_BOSSES = [
  "tipsy_troop",
  "chips_bettigan",
  "mr_wheezy",
  "pip_and_dot",
  "mangosteen",
  "phear_lap",
  "mr_chimes",
  "hopus_pocus",
  "pirouletta",
] as const;

export const CUPHEAD_CONTRACT_BOSSES = CUPHEAD_ISLES.slice(0, 3).flatMap(
  (isle) => isle.bosses
);

export const CUPHEAD_BASE_BOSSES = CUPHEAD_BASE_ISLES.flatMap(
  (isle) => isle.bosses
);

export const CUPHEAD_RUN_AND_GUNS = CUPHEAD_ISLES.flatMap((isle) => isle.runs);

export const CUPHEAD_MAP_WORLD: Readonly<Record<string, string>> =
  Object.fromEntries(CUPHEAD_ISLES.map((isle) => [isle.id, isle.world]));

export const CUPHEAD_WEAPONS = [
  "peashooter",
  "spread",
  "chaser",
  "lobber",
  "charge",
  "roundabout",
  "crackshot",
  "converge",
  "twist_up",
] as const;

export const CUPHEAD_SUPERS = [
  "energy_beam",
  "invincibility",
  "giant_ghost",
] as const;

export const CUPHEAD_CHARMS = [
  "heart",
  "coffee",
  "smoke_bomb",
  "p_sugar",
  "twin_heart",
  "whetstone",
  "astral_cookie",
] as const;

export const CUPHEAD_DLC_ITEMS = new Set([
  "crackshot",
  "converge",
  "twist_up",
  "astral_cookie",
]);

export const CUPHEAD_GRADES: readonly CupheadGrade[] = [
  "d_minus",
  "d",
  "d_plus",
  "c_minus",
  "c",
  "c_plus",
  "b_minus",
  "b",
  "b_plus",
  "a_minus",
  "a",
  "a_plus",
  "s",
  "p",
];

export const CUPHEAD_GRADE_LABEL: Readonly<Record<CupheadGrade, string>> = {
  d_minus: "D-",
  d: "D",
  d_plus: "D+",
  c_minus: "C-",
  c: "C",
  c_plus: "C+",
  b_minus: "B-",
  b: "B",
  b_plus: "B+",
  a_minus: "A-",
  a: "A",
  a_plus: "A+",
  s: "S",
  p: "P",
};

export const gradeRank = (grade: CupheadGrade | null) =>
  grade ? CUPHEAD_GRADES.indexOf(grade) : -1;

const NO_LEVEL: CupheadLevel = {
  played: false,
  completed: false,
  grade: null,
  difficulty: null,
  timeMs: null,
};

export const levelOf = (levels: CupheadLevels, key: string): CupheadLevel =>
  levels[key] ?? NO_LEVEL;

export const isContract = (level: CupheadLevel) =>
  level.completed &&
  (level.difficulty === "regular" || level.difficulty === "expert");

export const formatTime = (ms: number | null) => {
  if (!ms) return "–";
  const seconds = Math.floor(ms / 1000);
  return `${String(Math.floor(seconds / 60)).padStart(2, "0")}:${String(
    seconds % 60
  ).padStart(2, "0")}`;
};
