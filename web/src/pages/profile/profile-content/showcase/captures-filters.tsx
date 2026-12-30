import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  ChevronDownIcon,
  SortDescIcon,
  StackIcon,
} from "@primer/octicons-react";
import type { SouvenirSort } from "@types";
import { CaptureGameIcon } from "./capture-game-icon";
import {
  ALL_GAMES,
  CUSTOM_GAMES,
  type CaptureGame,
  type CaptureSort,
} from "./capture-model";
import { LibraryFiltersIcon } from "./library-icons";
import {
  TabMenu,
  TabMenuHeading,
  TabMenuItem,
  TabMenuRadioGroup,
  TabMenuRadioItem,
  TabMenuSeparator,
  TabMenuSwitch,
} from "./tab-menu";

const GAME_MENU_MIN_WIDTH = 240;
const SORT_MENU_MIN_WIDTH = 200;
const GAME_MENU_MAX_HEIGHT = "min(420px, 60vh)";
const GAME_MENU_USABLE_HEIGHT = 200;
const MENU_SPACE_BELOW_TRIGGER = 22;

interface CapturesGameMenuProps {
  games: CaptureGame[];
  total: number | undefined;
  value: string;
  isComplete: boolean;
  isDisabled: boolean;
  onOpen: () => void;
  onChange: (value: string) => void;
}

export function CapturesGameMenu({
  games,
  total,
  value,
  isComplete,
  isDisabled,
  onOpen,
  onChange,
}: Readonly<CapturesGameMenuProps>) {
  const { t } = useTranslation(["screenshots", "user_profile"]);

  const labelRef = useRef<HTMLSpanElement>(null);
  const [maxHeight, setMaxHeight] = useState(GAME_MENU_MAX_HEIGHT);

  const fitBelowTrigger = () => {
    const trigger = labelRef.current?.closest("button");
    if (!trigger) return;
    const room = Math.floor(
      window.innerHeight -
        trigger.getBoundingClientRect().bottom -
        MENU_SPACE_BELOW_TRIGGER
    );
    setMaxHeight(
      room >= GAME_MENU_USABLE_HEIGHT
        ? `min(420px, 60vh, ${room}px)`
        : GAME_MENU_MAX_HEIGHT
    );
  };

  const getTitle = (game: CaptureGame) =>
    game.value === CUSTOM_GAMES
      ? t("custom_games")
      : (game.title ?? t("unknown_game"));

  const getLabel = (game: CaptureGame) => {
    const title = getTitle(game);
    const isRepeated =
      game.shop !== "custom" &&
      games.some((other) => other !== game && getTitle(other) === title);
    return isRepeated ? `${title} · ${t(`store_${game.shop}`)}` : title;
  };

  const selected = games.find((game) => game.value === value);
  let label = t("all_games");
  if (selected) label = getTitle(selected);
  else if (value === CUSTOM_GAMES) label = t("custom_games");
  else if (value !== ALL_GAMES) label = t("game");

  return (
    <TabMenu
      label={t("game")}
      track="profile_sort"
      minWidth={GAME_MENU_MIN_WIDTH}
      maxHeight={maxHeight}
      isDisabled={isDisabled}
      onOpenChange={(isOpen) => {
        if (!isOpen) return;
        fitBelowTrigger();
        onOpen();
      }}
      square={{
        icon: <LibraryFiltersIcon size={20} />,
        value: label,
        isActive: value !== ALL_GAMES,
      }}
      trigger={
        <>
          <span ref={labelRef} className="captures__trigger" title={label}>
            {label}
          </span>
          <ChevronDownIcon size={12} />
        </>
      }
    >
      <TabMenuHeading>{t("game")}</TabMenuHeading>
      <TabMenuRadioGroup value={value} onValueChange={onChange}>
        <TabMenuRadioItem
          value={ALL_GAMES}
          icon={
            <span className="captures__all-games">
              <StackIcon size={14} />
            </span>
          }
          label={t("all_games")}
          count={total}
        />
        {isComplete &&
          games.map((game) => (
            <TabMenuRadioItem
              key={game.value}
              value={game.value}
              icon={
                <CaptureGameIcon
                  title={getTitle(game)}
                  iconUrl={game.value === CUSTOM_GAMES ? null : game.iconUrl}
                />
              }
              label={getLabel(game)}
              title={getLabel(game)}
              count={game.count}
            />
          ))}
      </TabMenuRadioGroup>
      {!isComplete && (
        <TabMenuItem label={t("loading", { ns: "user_profile" })} isDisabled />
      )}
    </TabMenu>
  );
}

const allSorts = [
  { value: "newest", label: "shots_sort_newest" },
  { value: "rarest", label: "shots_sort_rarest" },
  { value: "liked", label: "shots_sort_liked" },
] as const;

const souvenirSorts = [
  { value: "recent", label: "shots_sort_newest" },
  { value: "oldest", label: "shots_sort_oldest" },
  { value: "rare", label: "shots_sort_rarest" },
] as const;

interface CapturesSortMenuProps {
  kind: "all" | "souvenirs";
  sort: CaptureSort;
  souvenirSort: SouvenirSort;
  isGrouped: boolean;
  onSortChange: (sort: CaptureSort) => void;
  onSouvenirSortChange: (sort: SouvenirSort) => void;
  onGroupedChange: (isGrouped: boolean) => void;
}

export function CapturesSortMenu({
  kind,
  sort,
  souvenirSort,
  isGrouped,
  onSortChange,
  onSouvenirSortChange,
  onGroupedChange,
}: Readonly<CapturesSortMenuProps>) {
  const { t } = useTranslation(["user_profile", "screenshots"]);
  const value = kind === "all" ? sort : souvenirSort;
  const options = kind === "all" ? allSorts : souvenirSorts;
  const selected =
    options.find((option) => option.value === value) ?? options[0];

  return (
    <TabMenu
      label={t("sort_by", { ns: "screenshots" })}
      track="profile_sort"
      minWidth={SORT_MENU_MIN_WIDTH}
      square={{
        icon: <SortDescIcon size={20} />,
        value: t(selected.label),
      }}
      trigger={
        <>
          <SortDescIcon size={16} />
          <span className="captures__trigger">{t(selected.label)}</span>
          <ChevronDownIcon size={12} />
        </>
      }
    >
      <TabMenuHeading>{t("sort_by", { ns: "screenshots" })}</TabMenuHeading>
      <TabMenuRadioGroup
        value={value}
        onValueChange={(next) => {
          if (kind === "all") onSortChange(next as CaptureSort);
          else onSouvenirSortChange(next as SouvenirSort);
        }}
      >
        {options.map((option) => (
          <TabMenuRadioItem
            key={option.value}
            value={option.value}
            label={t(option.label)}
            mark="check"
          />
        ))}
      </TabMenuRadioGroup>
      {kind === "souvenirs" && (
        <>
          <TabMenuSeparator />
          <TabMenuSwitch
            label={t("shots_group_by_game")}
            checked={isGrouped}
            onCheckedChange={onGroupedChange}
          />
        </>
      )}
    </TabMenu>
  );
}
