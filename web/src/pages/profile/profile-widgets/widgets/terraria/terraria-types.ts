export const TERRARIA_WIDGET_TYPES = [
  "g_terraria_character",
  "g_terraria_equipment",
  "g_terraria_inventory",
  "g_terraria_bosses",
  "g_terraria_banners",
  "g_terraria_graveyard",
  "g_terraria_world",
  "g_terraria_dryad",
  "g_terraria_residents",
  "g_terraria_coins",
  "g_terraria_hunted",
  "g_terraria_ores",
  "g_terraria_guide",
  "g_terraria_hotbar",
  "g_terraria_playtime",
  "g_terraria_loadout",
  "g_terraria_gear",
  "g_terraria_worlds",
] as const;

export type TerrariaWidgetType = (typeof TERRARIA_WIDGET_TYPES)[number];

export const isTerrariaType = (type: string): type is TerrariaWidgetType =>
  (TERRARIA_WIDGET_TYPES as readonly string[]).includes(type);

export interface Item {
  id: number;
  prefix?: number;
  stack?: number;
  name?: string;
  prefixName?: string;
}

export type ItemList = (Item | null)[];

export interface Character {
  name: string;
  life: number;
  mana: number;
  difficulty: string;
  playtimeSeconds: number;
}

export interface Equipment {
  armor: ItemList;
  vanity: ItemList;
  dyes: ItemList;
  accessories: ItemList;
  vanityAccessories: ItemList;
  accessoryDyes: ItemList;
  misc: ItemList;
  hidden: boolean[];
}

export interface World {
  name: string;
  size: string;
  mode: string;
  evil: string;
  hardmode: boolean;
  forTheWorthy: boolean;
  createdAtMs: number | null;
  explored?: number;
  kills: number;
}

export interface Banner {
  banner: number;
  name: string | null;
  kills: number;
}

export interface TerrariaData {
  character?: Character | null;
  equipment?: Equipment;
  slots?: ItemList;
  coins?: ItemList;
  ammo?: ItemList;
  copper?: number;
  world?: World | null;
  worlds?: World[];
  bosses?: boolean[];
  banners?: Banner[];
  tombstones?: number;
  dryad?: { hallow: number; corruption: number; crimson: number };
  residents?: { id: number; name: string }[];
  ores?: { id: number; count: number }[];
  spelunker?: number;
  wallKills?: number;
}
