import {
  useEffect,
  useState,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { useTranslation } from "react-i18next";
import { CheckIcon, PlusIcon, SearchIcon } from "@primer/octicons-react";
import cn from "classnames";
import { useUserDetails } from "@renderer/hooks";
import type { WidgetType } from "../layout/layout-document";
import { hasWidgetRule, isCloudOnly } from "../layout/layout-rules";
import {
  WIDGET_REGISTRY,
  widgetSpec,
  type StatsGame,
  type WidgetCategory,
  type WidgetSpec,
} from "../registry/widget-registry";
import { WidgetMini } from "../registry/widget-mini";
import { GameGroups } from "./game-groups";
import { ENGLISH, matchesSearch, toSearchText } from "../search-text";
import { TrayPanel } from "./tray-panel";
import { useSlidingTab } from "./use-sliding-tab";
import "./widgets-panel.scss";
import { FilterEmpty, SearchEmpty } from "../settings/list-empty";
import { CloudTag, NoSaveTag } from "../settings/setting-controls";
import { useBalatroSlots } from "../widgets/balatro/use-balatro";
import { hasUsableBalatroSlot } from "../widgets/balatro/balatro-settings-model";
import {
  hasUsableCupheadSlot,
  useCupheadSlots,
} from "../widgets/cuphead/use-cuphead";
import {
  hasUsableHollowKnightSlot,
  useHollowKnightSlots,
} from "../widgets/hollow-knight/use-hollow-knight";
import { hasUsableRe4Save, useRe4Saves } from "../widgets/re4/use-re4";
import { useHasDaveSave } from "../widgets/dave/use-dave";
import { hasUsableHadesSlot, useHadesSlots } from "../widgets/hades/use-hades";
import {
  hasUsableHades2Slot,
  useHades2Slots,
} from "../widgets/hades2/use-hades2";
import { useHasRe7Save } from "../widgets/re7/use-re7";
import { useHasNineSolsSave } from "../widgets/nine-sols/use-nine-sols";
import { useHasVampireSurvivorsSave } from "../widgets/vampire-survivors/use-vampire-survivors";

type Filter = "all" | WidgetCategory;

const FILTERS: readonly Filter[] = ["all", "profile", "stats", "games"];
const GROUPS: readonly WidgetCategory[] = ["profile", "stats", "games"];
const PLACED_ORDER = { missing: 0, repeatable: 1, used: 2 } as const;

interface WidgetsPanelProps {
  placedTypes: ReadonlySet<WidgetType>;
  target: { col: number; row: number } | null;
  onClearTarget: () => void;
  onAdd: (type: WidgetType) => void;
  onDragStart: (event: ReactPointerEvent, type: WidgetType) => void;
  isTapToAdd: boolean;
  wasDragged: () => boolean;
  onClose: () => void;
  openGames: ReadonlySet<StatsGame>;
  onToggleGame: (game: StatsGame) => void;
}

export function WidgetsPanel({
  placedTypes,
  target,
  onClearTarget,
  onAdd,
  onDragStart,
  isTapToAdd,
  wasDragged,
  onClose,
  openGames,
  onToggleGame,
}: Readonly<WidgetsPanelProps>) {
  const { t, i18n } = useTranslation("user_profile");
  const { hasActiveSubscription } = useUserDetails();
  const balatroSlots = useBalatroSlots();
  const hasBalatroStats = hasUsableBalatroSlot(balatroSlots?.slots ?? null);
  const cupheadSlots = useCupheadSlots();
  const hollowKnightSlots = useHollowKnightSlots();
  const re4Saves = useRe4Saves();
  const hasDaveSave = useHasDaveSave();
  const hadesSlots = useHadesSlots();
  const hades2Slots = useHades2Slots();
  const hasRe7Save = useHasRe7Save();
  const hasNineSolsSave = useHasNineSolsSave();
  const hasVampireSurvivorsSave = useHasVampireSurvivorsSave();
  const statsKnown: Record<StatsGame, boolean> = {
    balatro: balatroSlots !== null,
    cuphead: cupheadSlots !== null,
    "hollow-knight": hollowKnightSlots !== null,
    re4: re4Saves !== null,
    "dave-the-diver": hasDaveSave !== null,
    hades: hadesSlots !== null,
    hades2: hades2Slots !== null,
    "resident-evil-7": hasRe7Save !== null,
    "nine-sols": hasNineSolsSave !== null,
    "vampire-survivors": hasVampireSurvivorsSave !== null,
  };
  const hasStats: Record<StatsGame, boolean> = {
    balatro: hasBalatroStats,
    cuphead: hasUsableCupheadSlot(cupheadSlots?.slots ?? null),
    "hollow-knight": hasUsableHollowKnightSlot(
      hollowKnightSlots?.slots ?? null
    ),
    re4: hasUsableRe4Save(re4Saves?.slots ?? null),
    "dave-the-diver": hasDaveSave === true,
    hades: hasUsableHadesSlot(hadesSlots?.slots ?? null),
    hades2: hasUsableHades2Slot(hades2Slots?.slots ?? null),
    "resident-evil-7": hasRe7Save === true,
    "nine-sols": hasNineSolsSave === true,
    "vampire-survivors": hasVampireSurvivorsSave === true,
  };
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<Filter>("all");
  const { listRef, pillRef } = useSlidingTab(filter);

  const targetCol = target?.col;
  const targetRow = target?.row;
  useEffect(() => {
    if (targetCol !== undefined) setQuery("");
  }, [targetCol, targetRow]);

  const needle = toSearchText(query);
  const inEnglish = i18n.getFixedT(ENGLISH, "user_profile");
  const matches = (spec: WidgetSpec) =>
    !needle ||
    matchesSearch(
      needle,
      [t, inEnglish].map(
        (say) =>
          `${say(`widget_${spec.id}_name`)} ${say(`widget_${spec.id}_desc`)}`
      )
    );

  const placedOrder = (spec: WidgetSpec) =>
    placedTypes.has(spec.id)
      ? PLACED_ORDER[spec.singleton ? "used" : "repeatable"]
      : PLACED_ORDER.missing;

  const groups = GROUPS.filter((group) => filter === "all" || filter === group)
    .map((group) => ({
      group,
      items: WIDGET_REGISTRY.filter(
        (spec) => spec.category === group && hasWidgetRule(spec.id)
      )
        .map((spec) => widgetSpec(spec.id))
        .filter(matches)
        .sort((a, b) => placedOrder(a) - placedOrder(b)),
    }))
    .filter(({ items }) => items.length > 0);

  const renderTile = (
    spec: WidgetSpec,
    name: string = t(`widget_${spec.id}_name`)
  ) => {
    const added = spec.singleton && placedTypes.has(spec.id);
    const cloudOnly = isCloudOnly(spec.id);
    const cloudLocked = cloudOnly && !hasActiveSubscription;
    const statsLocked = spec.statsGame ? !hasStats[spec.statsGame] : false;
    const statsShown = spec.statsGame ? statsKnown[spec.statsGame] : false;
    const locked = cloudLocked || statsLocked;
    const disabled = added || locked;
    let tileTitle: string | undefined;
    if (cloudLocked && !added) {
      tileTitle = t("widgets_tile_cloud_title", {
        name: t(`widget_${spec.id}_name`),
      });
    } else if (statsLocked && statsShown && !added) {
      tileTitle = t("widgets_tile_stats_title", {
        name: t(`widget_${spec.id}_name`),
      });
    } else if (!disabled) {
      tileTitle = t(
        isTapToAdd ? "widgets_tile_tap_title" : "widgets_tile_title",
        {
          name: t(`widget_${spec.id}_name`),
        }
      );
    }
    return (
      <button
        key={spec.id}
        type="button"
        className={cn("widget-tile", { "widget-tile--added": disabled })}
        aria-disabled={disabled}
        title={tileTitle}
        onPointerDown={(event) => {
          if (!disabled) onDragStart(event, spec.id);
        }}
        onClick={() => {
          if (disabled || wasDragged()) return;
          onAdd(spec.id);
        }}
      >
        <WidgetMini type={spec.id} />
        <span className="widget-tile__text">
          <b>
            <span>{name}</span>
            {cloudOnly && <CloudTag label={t("widget_cloud_tag")} />}
            {statsLocked && statsShown && !added && (
              <NoSaveTag label={t("widget_no_save_tag")} />
            )}
          </b>
          <span>{t(`widget_${spec.id}_desc`)}</span>
        </span>
        {added && (
          <em className="widget-tile__tag" title={t("widgets_on_profile")}>
            <CheckIcon size={12} />
          </em>
        )}
      </button>
    );
  };

  return (
    <TrayPanel
      title={t("widgets_panel_title")}
      subtitle={t(
        isTapToAdd ? "widgets_panel_tap_subtitle" : "widgets_panel_subtitle"
      )}
      onClose={onClose}
    >
      {target && (
        <div className="widgets-panel__target">
          <PlusIcon size={16} />
          {t("widgets_target", target)}
          <button type="button" onClick={onClearTarget}>
            {t("widgets_target_clear")}
          </button>
        </div>
      )}
      <label className="widgets-panel__search">
        <SearchIcon size={16} />
        <input
          type="text"
          spellCheck={false}
          value={query}
          placeholder={t("widgets_search")}
          aria-label={t("widgets_search")}
          onChange={(event) => setQuery(event.target.value)}
        />
      </label>
      <div
        ref={listRef}
        className="widgets-panel__tabs"
        role="tablist"
        aria-label={t("widgets_category")}
      >
        <span
          ref={pillRef}
          className="widgets-panel__pill"
          aria-hidden="true"
        />
        {FILTERS.map((value) => (
          <button
            key={value}
            type="button"
            role="tab"
            aria-selected={filter === value}
            onClick={() => setFilter(value)}
          >
            {t(`widget_category_${value}`)}
          </button>
        ))}
      </div>
      {groups.map(({ group, items }) => (
        <div key={group}>
          <div className="widgets-panel__group">
            <h3>{t(`widget_group_${group}`)}</h3>
            <span>{items.length}</span>
          </div>
          {group === "games" ? (
            <GameGroups
              items={items}
              placedTypes={placedTypes}
              searching={Boolean(needle)}
              openGames={openGames}
              onToggle={onToggleGame}
              renderTile={renderTile}
            />
          ) : (
            <div className="widgets-panel__tiles">
              {items.map((spec) => renderTile(spec))}
            </div>
          )}
        </div>
      ))}
      {groups.length === 0 &&
        (needle ? (
          <SearchEmpty query={query} onClear={() => setQuery("")} />
        ) : (
          <FilterEmpty onShowAll={() => setFilter("all")} />
        ))}
    </TrayPanel>
  );
}
