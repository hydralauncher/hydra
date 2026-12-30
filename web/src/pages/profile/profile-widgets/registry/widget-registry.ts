import type { ComponentType } from "react";
import type { WidgetSize } from "../layout/grid-model";
import {
  sanitizeLayout,
  type LayoutDocument,
  type WidgetSettings,
  type WidgetShape,
  type WidgetType,
} from "../layout/layout-document";
import {
  getLayoutRules,
  hasWidgetRule,
  isSingleton,
  widgetDefaults,
  widgetSizes,
} from "../layout/layout-rules";
import type { WidgetProps } from "../widgets/widget-props";
import type { WidgetSettingsProps } from "../settings/settings-props";
import { FavgamesSettings } from "../settings/favgames-settings";
import { normalizeFavgamesSettings } from "../widgets/favgames-settings-model";
import { FavgamesWidget } from "../widgets/favgames-widget";
import { NowWidget } from "../widgets/now-widget";
import { AchWidget } from "../widgets/ach-widget";
import { normalizeAchSettings } from "../widgets/ach-settings-model";
import { normalizeBadgesSettings } from "../widgets/badges-settings-model";
import { BadgesSettings } from "../settings/badges-settings";
import { AchSettings } from "../settings/ach-settings";
import { GenresWidget } from "../widgets/genres-widget";
import { normalizeGenresSettings } from "../widgets/genres-settings-model";
import { GenresSettings } from "../settings/genres-settings";
import { CollWidget } from "../widgets/coll-widget";
import { normalizeCollSettings } from "../widgets/coll-settings-model";
import { CollSettings } from "../settings/coll-settings";
import { NoteWidget } from "../widgets/note-widget";
import { normalizeNoteSettings } from "../widgets/note-settings-model";
import { NoteSettings } from "../settings/note-settings";
import { MusicWidget } from "../widgets/music-widget";
import { normalizeMusicSettings } from "../widgets/music-settings-model";
import { MusicSettings } from "../settings/music-settings";
import { CaseWidget } from "../widgets/case/case-widget";
import { normalizeCaseSettings } from "../widgets/case/case-settings-model";
import { CaseSettings } from "../settings/case-settings";
import { ShotsWidget } from "../widgets/shots-widget";
import { normalizeShotsSettings } from "../widgets/shots-settings-model";
import { ShotsSettings } from "../settings/shots-settings";
import { RevWidget } from "../widgets/rev-widget";
import { normalizeRevSettings } from "../widgets/rev-settings-model";
import { RevSettings } from "../settings/rev-settings";
import { PlatWidget } from "../widgets/plat-widget";
import { normalizePlatSettings } from "../widgets/plat-settings-model";
import { PlatSettings } from "../settings/plat-settings";
import { FriendsWidget } from "../widgets/friends-widget";
import { LevelWidget } from "../widgets/level-widget";
import { normalizeLevelSettings } from "../widgets/level-settings-model";
import { LevelSettings } from "../settings/level-settings";
import { BadgesWidget } from "../widgets/badges-widget";
import { StreakWidget } from "../widgets/streak-widget";
import { ActivityWidget } from "../widgets/activity-widget";
import { PlaytimeWidget } from "../widgets/playtime-widget";
import { normalizePlaytimeSettings } from "../widgets/playtime-settings-model";
import { PlaytimeSettings } from "../settings/playtime-settings";
import { BalatroSettings } from "../settings/balatro-settings";
import { normalizeBalatroSettings } from "../widgets/balatro/balatro-settings-model";
import { BalBestWidget } from "../widgets/balatro/balatro-best-widgets";
import {
  BalJokersWidget,
  BalJokerWidget,
} from "../widgets/balatro/balatro-joker-widgets";
import { BalHandsWidget } from "../widgets/balatro/balatro-hands-widget";
import { BalDecksWidget } from "../widgets/balatro/balatro-decks-widget";
import {
  BalCareerWidget,
  BalCollectionWidget,
  BalConsumablesWidget,
  BalShopWidget,
} from "../widgets/balatro/balatro-stats-widgets";
import { BalStakesWidget } from "../widgets/balatro/balatro-stakes-widgets";
import {
  CupheadAchSettings,
  CupheadSettings,
} from "../settings/cuphead-settings";
import {
  normalizeCupheadAchSettings,
  normalizeCupheadBossSettings,
  normalizeCupheadSettings,
} from "../widgets/cuphead/use-cuphead";
import { CupSlotsWidget } from "../widgets/cuphead/cuphead-slots-widget";
import { CupEquipWidget } from "../widgets/cuphead/cuphead-equip-widget";
import { CupListWidget } from "../widgets/cuphead/cuphead-list-widget";
import { CupDeathsWidget } from "../widgets/cuphead/cuphead-deaths-widget";
import { CupCoinsWidget } from "../widgets/cuphead/cuphead-coins-widget";
import { CupResultsWidget } from "../widgets/cuphead/cuphead-results-widget";
import { CupAchWidget } from "../widgets/cuphead/cuphead-ach-widget";
import { HollowKnightSettings } from "../settings/hollow-knight-settings";
import { normalizeHollowKnightSettings } from "../widgets/hollow-knight/use-hollow-knight";
import { HkSlotsWidget } from "../widgets/hollow-knight/hk-slots-widget";
import { HkCharmsWidget } from "../widgets/hollow-knight/hk-charms-widget";
import { HkJournalWidget } from "../widgets/hollow-knight/hk-journal-widget";
import { HkPantheonsWidget } from "../widgets/hollow-knight/hk-pantheons-widget";
import {
  HkAchievementIconsWidget,
  HkAchievementsWidget,
} from "../widgets/hollow-knight/hk-achievements-widget";
import { HkMapWidget } from "../widgets/hollow-knight/hk-map-widget";

import {
  Re4MercenariesSettings,
  Re4SlotSettings,
  Re4TypewriterSettings,
} from "../settings/re4-settings";
import {
  normalizeRe4MercSettings,
  normalizeRe4SlotSettings,
  normalizeRe4TypeSettings,
} from "../widgets/re4/re4-settings-model";
import type { Re4WidgetType } from "../widgets/re4/re4-types";
import type { DaveWidgetType } from "../widgets/dave/dave-types";
import type { Re7WidgetType } from "../widgets/re7/re7-types";
import {
  Re7ClockWidget,
  Re7EverywhereWidget,
  Re7GuardsWidget,
  Re7HealingWidget,
  Re7ItemBoxWidget,
  Re7RestartsWidget,
  Re7SurvivalWidget,
} from "../widgets/re7/re7-story-widgets";
import {
  Re7ArsenalWidget,
  Re7CoinsWidget,
  Re7FilesWidget,
  Re7KnifeWidget,
} from "../widgets/re7/re7-table-widgets";
import {
  Re7BirthdayWidget,
  Re7NightmareWidget,
  Re7TwentyOneWidget,
  Re7WinsWidget,
} from "../widgets/re7/re7-mode-widgets";
import {
  DaveAliveWidget,
  DaveArcadeWidget,
  DaveDepthWidget,
  DaveHaulWidget,
  DaveLogWidget,
  DaveLongestWidget,
} from "../widgets/dave/dave-dive-widgets";
import {
  DaveBossesWidget,
  DaveFishWidget,
  DaveKaijuWidget,
  DaveKillsWidget,
  DaveStarsWidget,
} from "../widgets/dave/dave-fish-widgets";
import {
  DaveDishesWidget,
  DaveNightWidget,
  DaveProfitWidget,
  DaveRankWidget,
  DaveStaffWidget,
  DaveTasteWidget,
} from "../widgets/dave/dave-sushi-widgets";
import type { NineSolsWidgetType } from "../widgets/nine-sols/nine-sols-types";
import {
  NineSolsArrowsWidget,
  NineSolsJadesWidget,
  NineSolsLoadoutWidget,
  NineSolsSkillsWidget,
} from "../widgets/nine-sols/nine-sols-gear-widgets";
import {
  NineSolsHealsWidget,
  NineSolsQiWidget,
} from "../widgets/nine-sols/nine-sols-pipe-widgets";
import {
  NineSolsBossesWidget,
  NineSolsDeathsWidget,
  NineSolsHoursWidget,
  NineSolsLevelWidget,
  NineSolsPaceWidget,
  NineSolsRecordWidget,
} from "../widgets/nine-sols/nine-sols-run-widgets";
import {
  NineSolsDatabaseWidget,
  NineSolsNodesWidget,
} from "../widgets/nine-sols/nine-sols-world-widgets";
import type { Persona5RoyalWidgetType } from "../widgets/persona-5-royal/persona-5-royal-types";
import { Persona5RoyalAwardsWidget } from "../widgets/persona-5-royal/persona-5-royal-awards-widget";
import {
  Persona5RoyalCardWidget,
  Persona5RoyalDateWidget,
  Persona5RoyalPlaytimeWidget,
  Persona5RoyalRunWidget,
} from "../widgets/persona-5-royal/persona-5-royal-run-widgets";
import {
  Persona5RoyalConfidantsWidget,
  Persona5RoyalSocialWidget,
  Persona5RoyalThievesWidget,
} from "../widgets/persona-5-royal/persona-5-royal-bond-widgets";
import {
  Persona5RoyalItemsWidget,
  Persona5RoyalPersonaWidget,
  Persona5RoyalVelvetWidget,
} from "../widgets/persona-5-royal/persona-5-royal-persona-widgets";
import {
  Persona5RoyalCalendarWidget,
  Persona5RoyalCallingWidget,
  Persona5RoyalJourneyWidget,
} from "../widgets/persona-5-royal/persona-5-royal-year-widgets";
import { Persona5RoyalSavesWidget } from "../widgets/persona-5-royal/persona-5-royal-saves-widget";
import { Re4CapsWidget } from "../widgets/re4/re4-caps-widget";
import { Re4CaseWidget } from "../widgets/re4/re4-case-widget";
import { Re4MercenariesWidget } from "../widgets/re4/re4-mercenaries-widget";
import { Re4StoryWidget } from "../widgets/re4/re4-story-widget";
import { Re4TypewriterWidget } from "../widgets/re4/re4-typewriter-widget";
import { HadesSettings } from "../settings/hades-settings";
import { normalizeHadesSettings } from "../widgets/hades/use-hades";
import { HxSaveSlotWidget } from "../widgets/hades/hx-save-slot-widget";
import { HxEscapesWidget } from "../widgets/hades/hx-escapes-widget";
import { HxResourcesWidget } from "../widgets/hades/hx-resources-widget";
import { HxDeathsWidget } from "../widgets/hades/hx-deaths-widget";
import { HxLastEscapeWidget } from "../widgets/hades/hx-last-escape-widget";
import { HxKeepsakesWidget } from "../widgets/hades/hx-keepsakes-widget";
import { HxMirrorWidget } from "../widgets/hades/hx-mirror-widget";
import { HxBondsWidget } from "../widgets/hades/hx-bonds-widget";
import { HxArmsWidget } from "../widgets/hades/hx-arms-widget";
import { HxRecordsWidget } from "../widgets/hades/hx-records-widget";
import { HxPropheciesWidget } from "../widgets/hades/hx-prophecies-widget";
import { HxFishingWidget } from "../widgets/hades/hx-fishing-widget";
import { HxFavoriteGodWidget } from "../widgets/hades/hx-favorite-god-widget";
import { HxGodSpeaksWidget } from "../widgets/hades/hx-god-speaks-widget";
import { Hades2Settings } from "../settings/hades2-settings";
import { normalizeHades2Settings } from "../widgets/hades2/use-hades2";
import { HxSaveSlotWidget as Hx2SaveSlotWidget } from "../widgets/hades2/hx2-save-slot-widget";
import { HxArcanaWidget as Hx2ArcanaWidget } from "../widgets/hades2/hx2-arcana-widget";
import { HxGraspWidget as Hx2GraspWidget } from "../widgets/hades2/hx2-grasp-widget";
import { HxInsightWidget as Hx2InsightWidget } from "../widgets/hades2/hx2-insight-widget";
import { HxLastNightWidget as Hx2LastNightWidget } from "../widgets/hades2/hx2-last-night-widget";
import { HxRoutesWidget as Hx2RoutesWidget } from "../widgets/hades2/hx2-routes-widget";
import { HxFavWeaponWidget as Hx2FavWeaponWidget } from "../widgets/hades2/hx2-fav-weapon-widget";
import { HxKeepsakesWidget as Hx2KeepsakesWidget } from "../widgets/hades2/hx2-keepsakes-widget";
import { HxFamiliarsWidget as Hx2FamiliarsWidget } from "../widgets/hades2/hx2-familiars-widget";
import { HxFavFamiliarWidget as Hx2FavFamiliarWidget } from "../widgets/hades2/hx2-fav-familiar-widget";
import { HxFavoriteGodWidget as Hx2FavoriteGodWidget } from "../widgets/hades2/hx2-favorite-god-widget";
import { HxGatheringWidget as Hx2GatheringWidget } from "../widgets/hades2/hx2-gathering-widget";
import { HxRecordsWidget as Hx2RecordsWidget } from "../widgets/hades2/hx2-records-widget";
import { HxRankWidget as Hx2RankWidget } from "../widgets/hades2/hx2-rank-widget";

export type WidgetCategory = "profile" | "stats" | "games";

export type StatsGame =
  | "balatro"
  | "cuphead"
  | "hollow-knight"
  | "re4"
  | "dave-the-diver"
  | "resident-evil-7"
  | "hades"
  | "hades2"
  | "nine-sols"
  | "persona-5-royal";

export interface WidgetSpec extends WidgetShape {
  id: WidgetType;
  category: WidgetCategory;
  sizes: readonly WidgetSize[];
  singleton: boolean;
  flush: boolean;
  usesHighlight: boolean;
  settingsScroll: "panel" | "inner";
  defaultSettings: WidgetSettings;
  Component?: ComponentType<WidgetProps>;
  Settings?: ComponentType<WidgetSettingsProps>;
  infoKey?: string;
  statsGame?: StatsGame;
  useIsHidden?: () => boolean;
}

type WidgetPresentation = Omit<
  WidgetSpec,
  "sizes" | "singleton" | "defaultSettings"
>;

const keepSettings = (settings: WidgetSettings): WidgetSettings => settings;

const spec = (
  id: WidgetType,
  category: WidgetCategory,
  extra: Partial<WidgetPresentation> = {}
): WidgetPresentation => ({
  id,
  category,
  flush: false,
  usesHighlight: false,
  settingsScroll: "panel",
  normalizeSettings: keepSettings,
  ...extra,
});

function balatro(
  id: WidgetType,
  Component: ComponentType<WidgetProps>
): WidgetPresentation {
  return spec(id, "games", {
    flush: true,
    statsGame: "balatro",
    normalizeSettings: normalizeBalatroSettings,
    Component,
    Settings: BalatroSettings,
  });
}

function cuphead(
  id: WidgetType,
  Component: ComponentType<WidgetProps>,
  normalizeSettings = normalizeCupheadSettings,
  Settings = CupheadSettings
): WidgetPresentation {
  return spec(id, "games", {
    flush: true,
    statsGame: "cuphead",
    normalizeSettings,
    Component,
    Settings,
  });
}

function hollowKnight(
  id: WidgetType,
  Component: ComponentType<WidgetProps>
): WidgetPresentation {
  return spec(id, "games", {
    flush: true,
    statsGame: "hollow-knight",
    normalizeSettings: normalizeHollowKnightSettings,
    Component,
    Settings: HollowKnightSettings,
  });
}

const re4 = (
  id: Re4WidgetType,
  extra: Partial<WidgetPresentation>
): WidgetPresentation =>
  spec(id, "games", { flush: true, statsGame: "re4", ...extra });

const dave = (
  id: DaveWidgetType,
  Component: ComponentType<WidgetProps>
): WidgetPresentation =>
  spec(id, "games", { flush: true, statsGame: "dave-the-diver", Component });

function hades(
  id: WidgetType,
  Component: ComponentType<WidgetProps>
): WidgetPresentation {
  return spec(id, "games", {
    flush: true,
    statsGame: "hades",
    normalizeSettings: normalizeHadesSettings,
    Component,
    Settings: HadesSettings,
  });
}

function hades2(
  id: WidgetType,
  Component: ComponentType<WidgetProps>
): WidgetPresentation {
  return spec(id, "games", {
    flush: true,
    statsGame: "hades2",
    normalizeSettings: normalizeHades2Settings,
    Component,
    Settings: Hades2Settings,
  });
}

const re7 = (
  id: Re7WidgetType,
  Component: ComponentType<WidgetProps>
): WidgetPresentation =>
  spec(id, "games", { flush: true, statsGame: "resident-evil-7", Component });

const nineSols = (
  id: NineSolsWidgetType,
  Component: ComponentType<WidgetProps>
): WidgetPresentation =>
  spec(id, "games", { flush: true, statsGame: "nine-sols", Component });

const persona5Royal = (
  id: Persona5RoyalWidgetType,
  Component: ComponentType<WidgetProps>
): WidgetPresentation =>
  spec(id, "games", { flush: true, statsGame: "persona-5-royal", Component });

export const WIDGET_REGISTRY: readonly WidgetPresentation[] = [
  spec("now", "profile", {
    flush: true,
    infoKey: "widget_now_info",
    Component: NowWidget,
  }),
  spec("favgames", "profile", {
    flush: true,
    normalizeSettings: normalizeFavgamesSettings,
    Component: FavgamesWidget,
    Settings: FavgamesSettings,
  }),
  spec("shots", "profile", {
    flush: true,
    normalizeSettings: normalizeShotsSettings,
    Component: ShotsWidget,
    Settings: ShotsSettings,
  }),
  spec("badges", "profile", {
    normalizeSettings: normalizeBadgesSettings,
    Component: BadgesWidget,
    Settings: BadgesSettings,
  }),
  spec("plat", "profile", {
    usesHighlight: true,
    normalizeSettings: normalizePlatSettings,
    Component: PlatWidget,
    Settings: PlatSettings,
  }),
  spec("rev", "profile", {
    flush: true,
    normalizeSettings: normalizeRevSettings,
    Component: RevWidget,
    Settings: RevSettings,
  }),
  spec("note", "profile", {
    flush: true,
    usesHighlight: true,
    normalizeSettings: normalizeNoteSettings,
    Component: NoteWidget,
    Settings: NoteSettings,
  }),
  spec("music", "profile", {
    flush: true,
    usesHighlight: true,
    settingsScroll: "inner",
    normalizeSettings: normalizeMusicSettings,
    Component: MusicWidget,
    Settings: MusicSettings,
  }),
  spec("case", "profile", {
    flush: true,
    usesHighlight: true,
    normalizeSettings: normalizeCaseSettings,
    Component: CaseWidget,
    Settings: CaseSettings,
  }),
  spec("coll", "profile", {
    flush: true,
    normalizeSettings: normalizeCollSettings,
    Component: CollWidget,
    Settings: CollSettings,
  }),
  spec("level", "stats", {
    usesHighlight: true,
    normalizeSettings: normalizeLevelSettings,
    Component: LevelWidget,
    Settings: LevelSettings,
  }),
  spec("playtime", "stats", {
    usesHighlight: true,
    infoKey: "widget_playtime_info",
    normalizeSettings: normalizePlaytimeSettings,
    Component: PlaytimeWidget,
    Settings: PlaytimeSettings,
  }),
  spec("ach", "stats", {
    flush: true,
    usesHighlight: true,
    normalizeSettings: normalizeAchSettings,
    Component: AchWidget,
    Settings: AchSettings,
  }),
  spec("activity", "stats", {
    usesHighlight: true,
    infoKey: "widget_activity_info",
    Component: ActivityWidget,
  }),
  spec("friends", "stats", {
    infoKey: "widget_friends_info",
    Component: FriendsWidget,
  }),
  spec("streak", "stats", {
    usesHighlight: true,
    Component: StreakWidget,
  }),
  spec("genres", "stats", {
    usesHighlight: true,
    normalizeSettings: normalizeGenresSettings,
    Component: GenresWidget,
    Settings: GenresSettings,
  }),
  balatro("g_bal_best", BalBestWidget),
  balatro("g_bal_jk1", BalJokerWidget),
  balatro("g_bal_jk5", BalJokersWidget),
  balatro("g_bal_hands", BalHandsWidget),
  balatro("g_bal_decks", BalDecksWidget),
  balatro("g_bal_col", BalCollectionWidget),
  balatro("g_bal_sum", BalCareerWidget),
  balatro("g_bal_shop", BalShopWidget),
  balatro("g_bal_cons", BalConsumablesWidget),
  balatro("g_bal_stakes", BalStakesWidget),
  cuphead("g_cup_slots", CupSlotsWidget),
  cuphead("g_cup_equip", CupEquipWidget),
  cuphead("g_cup_list", CupListWidget),
  cuphead("g_cup_deaths", CupDeathsWidget, normalizeCupheadBossSettings),
  cuphead("g_cup_coins", CupCoinsWidget),
  cuphead("g_cup_results", CupResultsWidget, normalizeCupheadBossSettings),
  cuphead(
    "g_cup_ach",
    CupAchWidget,
    normalizeCupheadAchSettings,
    CupheadAchSettings
  ),
  hollowKnight("g_hk_slots", HkSlotsWidget),
  hollowKnight("g_hk_charms", HkCharmsWidget),
  hollowKnight("g_hk_journal", HkJournalWidget),
  hollowKnight("g_hk_pantheons", HkPantheonsWidget),
  spec("g_hk_achievements", "games", {
    flush: true,
    statsGame: "hollow-knight",
    normalizeSettings: normalizeHollowKnightSettings,
    Component: HkAchievementsWidget,
  }),
  spec("g_hk_achievement_icons", "games", {
    flush: true,
    statsGame: "hollow-knight",
    normalizeSettings: normalizeHollowKnightSettings,
    Component: HkAchievementIconsWidget,
  }),
  hollowKnight("g_hk_map", HkMapWidget),
  re4("g_re4_story", {
    normalizeSettings: normalizeRe4SlotSettings,
    Component: Re4StoryWidget,
    Settings: Re4SlotSettings,
  }),
  re4("g_re4_merc", {
    normalizeSettings: normalizeRe4MercSettings,
    Component: Re4MercenariesWidget,
    Settings: Re4MercenariesSettings,
  }),
  re4("g_re4_case", {
    normalizeSettings: normalizeRe4SlotSettings,
    Component: Re4CaseWidget,
    Settings: Re4SlotSettings,
  }),
  re4("g_re4_caps", {
    normalizeSettings: normalizeRe4SlotSettings,
    Component: Re4CapsWidget,
    Settings: Re4SlotSettings,
  }),
  re4("g_re4_type", {
    normalizeSettings: normalizeRe4TypeSettings,
    Component: Re4TypewriterWidget,
    Settings: Re4TypewriterSettings,
  }),
  dave("g_dave_log", DaveLogWidget),
  dave("g_dave_rank", DaveRankWidget),
  dave("g_dave_fish", DaveFishWidget),
  dave("g_dave_bosses", DaveBossesWidget),
  dave("g_dave_stars", DaveStarsWidget),
  dave("g_dave_kills", DaveKillsWidget),
  dave("g_dave_haul", DaveHaulWidget),
  dave("g_dave_depth", DaveDepthWidget),
  dave("g_dave_longest", DaveLongestWidget),
  dave("g_dave_profit", DaveProfitWidget),
  dave("g_dave_night", DaveNightWidget),
  dave("g_dave_dishes", DaveDishesWidget),
  dave("g_dave_staff", DaveStaffWidget),
  dave("g_dave_kaiju", DaveKaijuWidget),
  dave("g_dave_arcade", DaveArcadeWidget),
  dave("g_dave_taste", DaveTasteWidget),
  dave("g_dave_alive", DaveAliveWidget),
  hades("g_hades_save_slot", HxSaveSlotWidget),
  hades("g_hades_last_escape", HxLastEscapeWidget),
  hades("g_hades_deaths", HxDeathsWidget),
  hades("g_hades_keepsakes", HxKeepsakesWidget),
  hades("g_hades_mirror", HxMirrorWidget),
  hades("g_hades_bonds", HxBondsWidget),
  hades("g_hades_arms", HxArmsWidget),
  hades("g_hades_records", HxRecordsWidget),
  hades("g_hades_resources", HxResourcesWidget),
  hades("g_hades_prophecies", HxPropheciesWidget),
  hades("g_hades_escapes", HxEscapesWidget),
  hades("g_hades_fishing", HxFishingWidget),
  hades("g_hades_favorite_god", HxFavoriteGodWidget),
  hades("g_hades_god_speaks", HxGodSpeaksWidget),
  hades2("g_hades2_save_slot", Hx2SaveSlotWidget),
  hades2("g_hades2_arcana", Hx2ArcanaWidget),
  hades2("g_hades2_grasp", Hx2GraspWidget),
  hades2("g_hades2_insight", Hx2InsightWidget),
  hades2("g_hades2_last_night", Hx2LastNightWidget),
  hades2("g_hades2_routes", Hx2RoutesWidget),
  hades2("g_hades2_fav_weapon", Hx2FavWeaponWidget),
  hades2("g_hades2_keepsakes", Hx2KeepsakesWidget),
  hades2("g_hades2_familiars", Hx2FamiliarsWidget),
  hades2("g_hades2_fav_familiar", Hx2FavFamiliarWidget),
  hades2("g_hades2_favorite_god", Hx2FavoriteGodWidget),
  hades2("g_hades2_gathering", Hx2GatheringWidget),
  hades2("g_hades2_records", Hx2RecordsWidget),
  hades2("g_hades2_rank", Hx2RankWidget),
  re7("g_re7_arsenal", Re7ArsenalWidget),
  re7("g_re7_everywhere", Re7EverywhereWidget),
  re7("g_re7_clock", Re7ClockWidget),
  re7("g_re7_coins", Re7CoinsWidget),
  re7("g_re7_files", Re7FilesWidget),
  re7("g_re7_knife", Re7KnifeWidget),
  re7("g_re7_guards", Re7GuardsWidget),
  re7("g_re7_healing", Re7HealingWidget),
  re7("g_re7_itembox", Re7ItemBoxWidget),
  re7("g_re7_survival", Re7SurvivalWidget),
  re7("g_re7_restarts", Re7RestartsWidget),
  re7("g_re7_twentyone", Re7TwentyOneWidget),
  re7("g_re7_wins", Re7WinsWidget),
  re7("g_re7_nightmare", Re7NightmareWidget),
  re7("g_re7_birthday", Re7BirthdayWidget),
  nineSols("g_nine_sols_record", NineSolsRecordWidget),
  nineSols("g_nine_sols_bosses", NineSolsBossesWidget),
  nineSols("g_nine_sols_deaths", NineSolsDeathsWidget),
  nineSols("g_nine_sols_pace", NineSolsPaceWidget),
  nineSols("g_nine_sols_hours", NineSolsHoursWidget),
  nineSols("g_nine_sols_level", NineSolsLevelWidget),
  nineSols("g_nine_sols_jades", NineSolsJadesWidget),
  nineSols("g_nine_sols_loadout", NineSolsLoadoutWidget),
  nineSols("g_nine_sols_skills", NineSolsSkillsWidget),
  nineSols("g_nine_sols_arrows", NineSolsArrowsWidget),
  nineSols("g_nine_sols_nodes", NineSolsNodesWidget),
  nineSols("g_nine_sols_database", NineSolsDatabaseWidget),
  nineSols("g_nine_sols_heals", NineSolsHealsWidget),
  nineSols("g_nine_sols_qi", NineSolsQiWidget),
  persona5Royal("g_persona_5_royal_card", Persona5RoyalCardWidget),
  persona5Royal("g_persona_5_royal_date", Persona5RoyalDateWidget),
  persona5Royal("g_persona_5_royal_playtime", Persona5RoyalPlaytimeWidget),
  persona5Royal("g_persona_5_royal_social", Persona5RoyalSocialWidget),
  persona5Royal("g_persona_5_royal_confidants", Persona5RoyalConfidantsWidget),
  persona5Royal("g_persona_5_royal_thieves", Persona5RoyalThievesWidget),
  persona5Royal("g_persona_5_royal_persona", Persona5RoyalPersonaWidget),
  persona5Royal("g_persona_5_royal_calendar", Persona5RoyalCalendarWidget),
  persona5Royal("g_persona_5_royal_velvet", Persona5RoyalVelvetWidget),
  persona5Royal("g_persona_5_royal_calling", Persona5RoyalCallingWidget),
  persona5Royal("g_persona_5_royal_run", Persona5RoyalRunWidget),
  persona5Royal("g_persona_5_royal_items", Persona5RoyalItemsWidget),
  persona5Royal("g_persona_5_royal_journey", Persona5RoyalJourneyWidget),
  persona5Royal("g_persona_5_royal_saves", Persona5RoyalSavesWidget),
  persona5Royal("g_persona_5_royal_awards", Persona5RoyalAwardsWidget),
];

const BY_ID = new Map(WIDGET_REGISTRY.map((item) => [item.id, item]));

export const widgetSpec = (type: WidgetType): WidgetSpec => ({
  ...(BY_ID.get(type) as WidgetPresentation),
  sizes: widgetSizes(type),
  singleton: isSingleton(type),
  defaultSettings: widgetDefaults(type),
});

export const isWidgetType = (value: unknown): value is WidgetType =>
  typeof value === "string" &&
  BY_ID.has(value as WidgetType) &&
  hasWidgetRule(value);

export const parseLayout = (input: unknown): LayoutDocument | null => {
  const rules = getLayoutRules();
  if (!rules) return null;
  return sanitizeLayout(
    input,
    rules,
    (type) => BY_ID.get(type as WidgetType) ?? null
  );
};
