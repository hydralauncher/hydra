export type Re4WidgetType =
  "g_re4_story" | "g_re4_merc" | "g_re4_case" | "g_re4_caps" | "g_re4_type";

export const RE4_WIDGET_TYPES: readonly Re4WidgetType[] = [
  "g_re4_story",
  "g_re4_merc",
  "g_re4_case",
  "g_re4_caps",
  "g_re4_type",
];

export const isRe4Type = (type: string): type is Re4WidgetType =>
  (RE4_WIDGET_TYPES as readonly string[]).includes(type);

export type Re4SaveKind =
  "typewriter" | "chapter_end" | "final" | "new_round" | "corrupt";

export interface Re4Save {
  slot: number;
  kind: Re4SaveKind | null;
  chapter: string | null;
  saves: number;
  playtimeSeconds: number;
  round: number;
  professional: boolean;
  savedAt: string | null;
}

export interface Re4Story {
  separateWays: boolean;
  cleared: boolean;
  completedChapter: string | null;
  playtimeSeconds: number;
  hitRatio: number;
  kills: number;
  deaths: number;
}

export type Re4Character = "leon" | "ada" | "krauser" | "hunk" | "wesker";
export type Re4Stage = "pueblo" | "castle" | "base" | "waterworld";

export interface Re4StageBest {
  stage: Re4Stage;
  character: Re4Character;
  score: number;
  stars: number;
}

export interface Re4Mercenaries {
  best: Re4Stage | null;
  stages: Re4StageBest[];
}

export interface Re4Levels {
  firepower: number;
  firingSpeed: number;
  reloadSpeed: number;
  capacity: number;
}

export type Re4ItemKind =
  "weapon" | "ammo" | "grenade" | "recovery" | "weapon_part";

export interface Re4CaseItem {
  id: number;
  name: string;
  kind: Re4ItemKind | null;
  column: number;
  row: number;
  columns: number;
  rows: number;
  orientation: number;
  count: number | null;
  hasUnlimitedAmmo: boolean;
  levels: Re4Levels | null;
  equipped: boolean;
}

export type Re4CaseSize = "s" | "m" | "l" | "xl";

export interface Re4Case {
  size: Re4CaseSize;
  columns: number;
  rows: number;
  cellsUsed: number;
  items: Re4CaseItem[];
}
