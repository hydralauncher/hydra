import { useTranslation } from "react-i18next";
import { createGameText } from "../slot-game/game-text";
import { isRecord } from "../slot-game/slot-section";
import { DEFAULT_LOCATION } from "./hades2-constants";

export type Hades2Lang = "en" | "pt-BR";

export const HADES2_UI_KEYS = {
  nights: "widget_hades2_ui_nights",
  clears: "widget_hades2_ui_clears",
  lastPlayed: "widget_hades2_ui_last_played",
  grasp: "widget_hades2_ui_grasp",
  trueEnding: "widget_hades2_ui_true_ending",
  cards: "widget_hades2_ui_cards",
  equipped: "widget_hades2_ui_equipped",
  night: "widget_hades2_ui_night",
  fear: "widget_hades2_ui_fear",
  fastest: "widget_hades2_ui_fastest",
  none: "widget_hades2_ui_none",
  locked: "widget_hades2_ui_locked",
  carried: "widget_hades2_ui_carried",
  rank: "widget_hades2_ui_rank",
  kept: "widget_hades2_ui_kept",
  fams: "widget_hades2_ui_fams",
  level: "widget_hades2_ui_level",
  runs: "widget_hades2_ui_runs",
  picked: "widget_hades2_ui_picked",
  favGod: "widget_hades2_ui_fav_god",
  favOf: "widget_hades2_ui_fav_of",
  favWeapon: "widget_hades2_ui_fav_weapon",
  favFamiliar: "widget_hades2_ui_fav_familiar",
  insights: "widget_hades2_ui_insights",
  maxed: "widget_hades2_ui_maxed",
  ranksUp: "widget_hades2_ui_ranks_up",
  noPicks: "widget_hades2_ui_no_picks",
  fishKinds: "widget_hades2_ui_fish_kinds",
  vanquished: "widget_hades2_ui_vanquished",
  prophecies: "widget_hades2_ui_prophecies",
  noRank: "widget_hades2_ui_no_rank",
  rankOf: "widget_hades2_ui_rank_of",
  underworld: "widget_hades2_ui_underworld",
  surface: "widget_hades2_ui_surface",
  failedIn: "widget_hades2_ui_failed_in",
  struckDown: "widget_hades2_ui_struck_down",
  fellAt: "widget_hades2_ui_fell_at",
  hammer: "widget_hades2_ui_hammer",
  rarityCommon: "widget_hades2_ui_rarity_common",
  rarityRare: "widget_hades2_ui_rarity_rare",
  rarityEpic: "widget_hades2_ui_rarity_epic",
  rarityHeroic: "widget_hades2_ui_rarity_heroic",
  rarityLegendary: "widget_hades2_ui_rarity_legendary",
  rarityDuo: "widget_hades2_ui_rarity_duo",
  arcana: "widget_hades2_ui_arcana",
  familiars: "widget_hades2_ui_familiars",
  gathering: "widget_hades2_ui_gathering",
  keepsakes: "widget_hades2_ui_keepsakes",
  records: "widget_hades2_ui_records",
  flora: "widget_hades2_ui_flora",
  cleared: "widget_hades2_ui_cleared",
} as const;

export type Hades2UiKey = keyof typeof HADES2_UI_KEYS;

const GAME_LABEL_FALLBACK: Readonly<Record<string, Hades2UiKey>> = {
  CardTable: "arcana",
  FamiliarShopScreen_Title: "familiars",
  WeaponShop_Tools: "gathering",
  HarvestPointPlural: "flora",
  AwardMenu_Title: "keepsakes",
  GameStatsScreen_Title: "records",
  RunHistoryScreen_Cleared: "cleared",
  BountyBoard_UnderworldRun: "underworld",
  BountyBoard_SurfaceRun: "surface",
  WeaponUpgradeScreen_Kills: "vanquished",
  WeaponUpgradeScreen_Clears: "clears",
  WeaponUpgradeScreen_ClearTimeRecord_Underworld: "fastest",
  WeaponUpgradeScreen_ShrinePointRecord_Underworld: "fear",
};

export type Hades2LabelVars = Partial<
  Record<"a" | "b" | "n" | "g" | "p", string | number>
>;

interface TextEntry {
  n?: string | null;
  d?: string | null;
}

const GAME_NAME = "Hades II";
const SECONDS_PER_HOUR = 3600;
const SECONDS_PER_MINUTE = 60;
const MS_PER_SECOND = 1000;
const BRACKETED = /\[[^\]]*\]/g;

const clean = (value: string) => value.replace(BRACKETED, "");

interface GameText {
  str: Record<string, Record<string, Record<string, unknown>> | undefined>;
}

const EMPTY_TEXT: GameText = { str: {} };

const isGameText = (value: unknown): value is GameText =>
  isRecord(value) && isRecord(value.str);

const useGameText = createGameText<GameText>(EMPTY_TEXT, isGameText);

const asString = (value: unknown) => (typeof value === "string" ? value : "");

const asEntry = (value: unknown): TextEntry | null =>
  isRecord(value) ? (value as TextEntry) : null;

export interface Hades2Text {
  lang: Hades2Lang;
  ready: boolean;
  L: (key: Hades2UiKey, vars?: Hades2LabelVars) => string;
  T: (cat: string, id: string, field?: "n" | "d") => string | null;
  G: (key: string) => string;
  N: (value: number | null | undefined) => string;
  time: (seconds: number | null | undefined) => string;
  date: (timestamp: number) => string;
  rarity: (rarity: string) => string;
  location: (id: string) => string;
}

export function useHades2Text(assetsBaseUrl: string): Hades2Text {
  const { t, i18n } = useTranslation("user_profile");
  const game = useGameText(assetsBaseUrl);
  const lang: Hades2Lang = i18n.language?.toLowerCase().startsWith("pt")
    ? "pt-BR"
    : "en";
  const str = game?.str ?? {};
  const table = (code: string, cat: string) => str[code]?.[cat];
  const formatter = new Intl.NumberFormat(lang);

  const L = (key: Hades2UiKey, vars?: Hades2LabelVars) =>
    t(HADES2_UI_KEYS[key], { ...vars });

  const G = (key: string) => {
    const own = table(lang, "game")?.[key];
    const english = table("en", "game")?.[key];
    if (typeof own === "string" && own) return clean(own);
    if (typeof english === "string" && english) return clean(english);
    const fallback = GAME_LABEL_FALLBACK[key];
    return fallback ? L(fallback) : "";
  };

  return {
    lang,
    ready: game !== null,
    L,
    T: (cat, id, field = "n") => {
      const own = asEntry(table(lang, cat)?.[id]);
      const english = asEntry(table("en", cat)?.[id]);
      const value = asString(own?.[field]) || asString(english?.[field]);
      if (value) return clean(value);
      return field === "n" ? id : null;
    },
    G,
    N: (value) => formatter.format(value ?? 0),
    time: (seconds) => {
      if (seconds === null || seconds === undefined) return "—";
      const total = Math.round(seconds);
      const hours = Math.floor(total / SECONDS_PER_HOUR);
      const minutes = Math.floor(
        (total % SECONDS_PER_HOUR) / SECONDS_PER_MINUTE
      );
      const rest = String(total % SECONDS_PER_MINUTE).padStart(2, "0");
      if (hours) return `${hours}:${String(minutes).padStart(2, "0")}:${rest}`;
      return `${minutes}:${rest}`;
    },
    date: (timestamp) =>
      new Intl.DateTimeFormat(lang, {
        day: "2-digit",
        month: "short",
        year: "numeric",
      }).format(new Date(timestamp * MS_PER_SECOND)),
    rarity: (rarity) => {
      const key = `rarity${rarity}` as Hades2UiKey;
      return key in HADES2_UI_KEYS ? L(key) : rarity;
    },
    location: (id) => G(id) || G(DEFAULT_LOCATION) || GAME_NAME,
  };
}
