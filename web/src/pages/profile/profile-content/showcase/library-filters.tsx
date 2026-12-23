import { useTranslation } from "react-i18next";
import {
  AppsIcon,
  FileDirectoryIcon,
  FilterIcon,
  HeartIcon,
  LockIcon,
} from "@primer/octicons-react";
import { useFormat } from "@renderer/hooks";
import { ClassicsIcon } from "@renderer/pages/library/category-filter";
import { SourceIcon } from "@renderer/pages/library/source-icon";
import type { GameCollection } from "@types";
import { useTip } from "../../profile-widgets/tooltip/use-tip";
import {
  LIBRARY_STORES,
  toCollectionShow,
  type LibraryCounts,
} from "./library-model";
import {
  TabMenu,
  TabMenuHeading,
  TabMenuRadioGroup,
  TabMenuRadioItem,
  TabMenuSeparator,
  TabMenuSwitch,
} from "./tab-menu";
import type { LibraryFilters, LibraryShow, LibraryStore } from "./tab-state";

const MENU_WIDTH = 300;
const MENU_MAX_HEIGHT = "min(560px, 70vh)";

interface LibraryFiltersMenuProps {
  filters: LibraryFilters;
  activeCount: number;
  counts: LibraryCounts;
  collections: GameCollection[];
  isMe: boolean;
  hasAchievements: boolean;
  isDisabled: boolean;
  onFiltersChange: (update: Partial<LibraryFilters>) => void;
}

export function useStoreLabel() {
  const { t } = useTranslation(["user_profile", "library"]);
  return (store: LibraryStore) =>
    store === "classics"
      ? t("platform_classics")
      : t(`library_${store}`, { ns: "library" });
}

function StoreIcon({ store }: Readonly<{ store: LibraryStore }>) {
  return store === "classics" ? (
    <ClassicsIcon size={16} />
  ) : (
    <SourceIcon source={store} size={16} />
  );
}

export function LibraryFiltersMenu({
  filters,
  activeCount,
  counts,
  collections,
  isMe,
  hasAchievements,
  isDisabled,
  onFiltersChange,
}: Readonly<LibraryFiltersMenuProps>) {
  const { t } = useTranslation(["user_profile", "library", "sidebar"]);
  const { formatNumber } = useFormat();
  const tip = useTip();
  const getStoreLabel = useStoreLabel();
  const stores = LIBRARY_STORES.filter((store) => counts.stores.has(store));

  return (
    <TabMenu
      label={t("filters", { ns: "library" })}
      track="profile_library_filters"
      width={MENU_WIDTH}
      maxHeight={MENU_MAX_HEIGHT}
      isDisabled={isDisabled}
      trigger={
        <>
          <FilterIcon size={16} />
          {t("filters", { ns: "library" })}
          {activeCount > 0 && (
            <span className="library-view__filter-count">
              {formatNumber(activeCount)}
            </span>
          )}
        </>
      }
    >
      <TabMenuHeading>{t("filters_show")}</TabMenuHeading>
      <TabMenuRadioGroup
        value={filters.show}
        onValueChange={(show) => onFiltersChange({ show: show as LibraryShow })}
      >
        <TabMenuRadioItem
          value="all"
          icon={<AppsIcon size={16} />}
          label={t("all_games", { ns: "library" })}
          count={counts.all}
        />
        <TabMenuRadioItem
          value="favorites"
          icon={<HeartIcon size={16} />}
          label={t("favorites", { ns: "library" })}
          count={counts.favorites}
        />
        {isMe && (
          <div {...tip({ kind: "text", text: t("filter_hidden_games_tip") })}>
            <TabMenuRadioItem
              value="hidden"
              icon={<LockIcon size={16} />}
              label={t("filter_hidden_games")}
              count={counts.hidden}
            />
          </div>
        )}
        {collections.map((collection) => (
          <TabMenuRadioItem
            key={collection.id}
            value={toCollectionShow(collection.id)}
            icon={<FileDirectoryIcon size={16} />}
            label={collection.name}
            count={counts.collections.get(collection.id) ?? 0}
          />
        ))}
      </TabMenuRadioGroup>

      {stores.length > 1 && (
        <>
          <TabMenuSeparator />
          <TabMenuHeading>
            {t("libraries_label", { ns: "sidebar" })}
          </TabMenuHeading>
          <TabMenuRadioGroup
            value={filters.store ?? ""}
            onValueChange={(store) =>
              onFiltersChange({
                store: store === filters.store ? null : (store as LibraryStore),
              })
            }
          >
            {stores.map((store) => (
              <TabMenuRadioItem
                key={store}
                value={store}
                icon={<StoreIcon store={store} />}
                label={getStoreLabel(store)}
                count={counts.stores.get(store) ?? 0}
                keepOpen
              />
            ))}
          </TabMenuRadioGroup>
        </>
      )}

      {hasAchievements && (
        <>
          <TabMenuSeparator />
          <TabMenuSwitch
            label={t("filter_only_completed")}
            checked={filters.onlyCompleted}
            onCheckedChange={(onlyCompleted) =>
              onFiltersChange({ onlyCompleted })
            }
          />
        </>
      )}
    </TabMenu>
  );
}
