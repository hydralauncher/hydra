import {
  useRef,
  useState,
  type ComponentProps,
  type FocusEvent,
  type MouseEvent,
  type PointerEvent,
} from "react";
import { createPortal, flushSync } from "react-dom";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import {
  AppsIcon,
  FileDirectoryIcon,
  KebabHorizontalIcon,
  LockIcon,
  PlusIcon,
} from "@primer/octicons-react";
import { ConfirmationModal } from "@renderer/components";
import {
  PHONE_LAYOUT_QUERY,
  useMediaQuery,
} from "@renderer/components/sidebar/sidebar-state";
import { useFormat } from "@renderer/hooks";
import { ClassicsIcon } from "@renderer/pages/library/category-filter";
import { SourceIcon } from "@renderer/pages/library/source-icon";
import type { GameCollection } from "@types";
import { useTip } from "../../profile-widgets/tooltip/use-tip";
import { LibraryCollectionEditor } from "./library-collection-editor";
import {
  LibraryCollectionMenu,
  type LibraryCollectionAction,
  type OpenCollectionMenu,
} from "./library-collection-menu";
import { LibraryFiltersIcon, LibraryHeartIcon } from "./library-icons";
import {
  LIBRARY_STORES,
  toCollectionShow,
  type LibraryCounts,
} from "./library-model";
import {
  TabMenu,
  TabMenuHeading,
  TabMenuItem,
  TabMenuRadioGroup,
  TabMenuRadioItem,
  TabMenuSeparator,
  TabMenuSwitch,
} from "./tab-menu";
import type { LibraryFilters, LibraryShow, LibraryStore } from "./tab-state";
import { useLibraryCollectionActions } from "./use-library-collection-actions";
import { addWidget } from "../../profile-widgets/add/add-widget";
import "./library-filters.scss";

const MENU_WIDTH = 300;
const MENU_MAX_HEIGHT = "min(560px, 70vh)";
const DRAFT = "draft";
const MESSAGES = ".saved-layout-toast, .toast";

const isInMessage = (target: EventTarget | null) =>
  target instanceof Element && target.closest(MESSAGES) !== null;

type InteractOutsideEvent = Parameters<
  NonNullable<ComponentProps<typeof TabMenu>["onInteractOutside"]>
>[0];

interface LibraryFiltersMenuProps {
  userId: string;
  filters: LibraryFilters;
  activeLabels: string[];
  counts: LibraryCounts;
  collections: GameCollection[];
  isMe: boolean;
  hasAchievements: boolean;
  isDisabled: boolean;
  onFiltersChange: (update: Partial<LibraryFilters>) => void;
  onFocusTrigger: () => void;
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
  userId,
  filters,
  activeLabels,
  counts,
  collections,
  isMe,
  hasAchievements,
  isDisabled,
  onFiltersChange,
  onFocusTrigger,
}: Readonly<LibraryFiltersMenuProps>) {
  const { t } = useTranslation(["user_profile", "library", "sidebar"]);
  const { formatNumber } = useFormat();
  const isPhone = useMediaQuery(PHONE_LAYOUT_QUERY);
  const activeCount = activeLabels.length;
  const tip = useTip();
  const getStoreLabel = useStoreLabel();
  const stores = LIBRARY_STORES.filter((store) => counts.stores.has(store));
  const { create, rename, remove, copyLink } =
    useLibraryCollectionActions(userId);

  const [isOpen, setIsOpen] = useState(false);
  const [editing, setEditing] = useState<string | null>(null);
  const [collectionMenu, setCollectionMenu] =
    useState<OpenCollectionMenu | null>(null);
  const [deleting, setDeleting] = useState<GameCollection | null>(null);
  const [isDeleting, setIsDeleting] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const shieldRef = useRef<HTMLDivElement>(null);
  const isShieldPressedRef = useRef(false);
  const draftNameRef = useRef("");
  const menuCollectionRef = useRef<GameCollection | null>(null);
  const isLeavingRef = useRef(false);
  const isOutsideRef = useRef(false);

  const isTyping = () =>
    inputRef.current !== null && document.activeElement === inputRef.current;

  const focusRow = (key: string) => {
    requestAnimationFrame(() => {
      const row = menuRef.current
        ?.querySelector(`[data-collection-row="${key}"]`)
        ?.querySelector<HTMLElement>("[role^=menuitem]");
      const target =
        row ?? menuRef.current?.closest<HTMLElement>("[role=menu]");
      target?.focus();
    });
  };

  const leaveEditor = () => {
    if (!editing) return;
    isLeavingRef.current = true;
    const isKept = editing === DRAFT && inputRef.current?.value.trim() !== "";
    if (isKept) inputRef.current?.blur();
    else setEditing(null);
  };

  const cancelEditor = () => {
    if (!editing) return;
    isLeavingRef.current = true;
    setEditing(null);
    focusRow(editing);
  };

  const startEditing = (key: string) => {
    isLeavingRef.current = false;
    draftNameRef.current = "";
    setEditing(key);
  };

  const closeMenu = () => {
    const draftName = editing === DRAFT ? (inputRef.current?.value ?? "") : "";
    const isKept = draftName.trim() !== "";
    draftNameRef.current = isKept ? draftName : "";
    isLeavingRef.current = true;
    if (!isKept) setEditing(null);
    setCollectionMenu(null);
    setIsOpen(false);
  };

  const handleOpenChange = (open: boolean) => {
    const isOutside = isOutsideRef.current;
    isOutsideRef.current = false;
    if (!open && !isOutside && isTyping()) {
      cancelEditor();
      return;
    }
    if (open) {
      isLeavingRef.current = false;
      isShieldPressedRef.current = false;
      setIsOpen(true);
    } else {
      closeMenu();
    }
  };

  const handleInteractOutside = (event: InteractOutsideEvent) => {
    const { target } = event.detail.originalEvent;
    if (target === shieldRef.current || isInMessage(target)) {
      event.preventDefault();
    } else {
      isOutsideRef.current = true;
    }
  };

  const handlePointerDown = (event: PointerEvent) => {
    if (event.target === inputRef.current) isLeavingRef.current = false;
    else if (isTyping()) leaveEditor();
  };

  const handleBlur = (event: FocusEvent) => {
    const input = inputRef.current;
    if (event.target !== input || isLeavingRef.current || input.disabled) {
      return;
    }
    const menu = menuRef.current?.closest("[role=menu]");
    if (menu?.contains(event.relatedTarget)) input.focus();
  };

  const openCollectionMenu = (
    collection: GameCollection,
    position: { x: number; y: number }
  ) => {
    menuCollectionRef.current = collection;
    setCollectionMenu({ collection, ...position });
  };

  const handleRowContextMenu =
    (collection: GameCollection) => (event: MouseEvent<HTMLElement>) => {
      event.preventDefault();
      const box = event.currentTarget.getBoundingClientRect();
      const isPointer = event.clientX > 0 || event.clientY > 0;
      openCollectionMenu(collection, {
        x: isPointer ? event.clientX : box.left + box.width / 2,
        y: isPointer ? event.clientY : box.bottom,
      });
    };

  const focusAfterUndo = (key: string) => {
    const focused = document.activeElement;
    if (focused !== document.body && !isInMessage(focused)) return;
    if (menuRef.current) focusRow(key);
    else onFocusTrigger();
  };

  const handleCollectionMenuClosed = (
    action: LibraryCollectionAction | null
  ) => {
    const collection = menuCollectionRef.current;
    if (!collection || !menuRef.current) return;
    if (action === "rename") {
      startEditing(collection.id);
    } else if (action === "delete") {
      closeMenu();
      setDeleting(collection);
    } else {
      if (action === "copy") {
        void copyLink(collection);
      } else if (action === "show-on-overview") {
        void addWidget("coll", { collectionId: collection.id }, () =>
          focusAfterUndo(collection.id)
        );
      }
      focusRow(collection.id);
    }
  };

  const submitDraft = async (name: string) => {
    const result = await create(name);
    if (typeof result === "string") return result;
    isLeavingRef.current = true;
    setEditing(null);
    focusRow(result.id);
    return null;
  };

  const submitRename = (collection: GameCollection) => async (name: string) => {
    const error = await rename(collection, name);
    if (error) return error;
    isLeavingRef.current = true;
    flushSync(() => setEditing(null));
    focusRow(collection.id);
    return null;
  };

  const closeDeletion = () => {
    if (isDeleting) return;
    setDeleting(null);
    requestAnimationFrame(onFocusTrigger);
  };

  const confirmDeletion = async () => {
    if (!deleting) return;
    setIsDeleting(true);
    const isRemoved = await remove(deleting);
    setIsDeleting(false);
    if (!isRemoved) return;
    if (filters.show === toCollectionShow(deleting.id)) {
      onFiltersChange({ show: "all" });
    }
    setDeleting(null);
    requestAnimationFrame(onFocusTrigger);
  };

  const hiddenTip = tip({ kind: "text", text: t("filter_hidden_games_tip") });

  return (
    <>
      {isOpen &&
        createPortal(
          <div
            ref={shieldRef}
            aria-hidden="true"
            className="library-filters-shield"
            onMouseDown={(event) => event.preventDefault()}
            onPointerDown={() => {
              isShieldPressedRef.current = true;
            }}
            onClick={() => {
              if (isShieldPressedRef.current) closeMenu();
            }}
            onContextMenu={(event) => {
              event.preventDefault();
              closeMenu();
            }}
          />,
          document.body
        )}
      <TabMenu
        open={isOpen}
        onOpenChange={handleOpenChange}
        onInteractOutside={handleInteractOutside}
        label={t("filters", { ns: "library" })}
        track="library_filters"
        width={MENU_WIDTH}
        maxHeight={MENU_MAX_HEIGHT}
        isDisabled={isDisabled}
        square={{
          icon: <LibraryFiltersIcon size={20} />,
          value: activeLabels.join(", "),
          isActive: activeCount > 0,
          count: activeCount,
        }}
        trigger={
          <>
            <LibraryFiltersIcon size={16} />
            {t("filters", { ns: "library" })}
            {activeCount > 0 && (
              <span className="library-view__filter-count">
                {formatNumber(activeCount)}
              </span>
            )}
          </>
        }
      >
        <div
          ref={menuRef}
          role="presentation"
          className="library-view__menu"
          onPointerDownCapture={handlePointerDown}
          onPointerMoveCapture={(event) => {
            if (isTyping()) event.stopPropagation();
          }}
          onBlur={handleBlur}
        >
          <TabMenuHeading>{t("filters_show")}</TabMenuHeading>
          <TabMenuRadioGroup
            value={filters.show}
            onValueChange={(show) =>
              onFiltersChange({ show: show as LibraryShow })
            }
          >
            <TabMenuRadioItem
              value="all"
              icon={<AppsIcon size={16} />}
              label={t("all_games", { ns: "library" })}
              count={counts.all}
            />
            <TabMenuRadioItem
              value="favorites"
              icon={<LibraryHeartIcon size={16} />}
              label={t("favorites", { ns: "library" })}
              count={counts.favorites}
            />
            {isMe && (
              <div {...hiddenTip} onPointerMove={hiddenTip.onPointerEnter}>
                <TabMenuRadioItem
                  value="hidden"
                  icon={<LockIcon size={16} />}
                  label={t("filter_hidden_games")}
                  count={counts.hidden}
                />
              </div>
            )}
            {collections.map((collection) =>
              editing === collection.id ? (
                <LibraryCollectionEditor
                  key={collection.id}
                  inputRef={inputRef}
                  initialName={collection.name}
                  onSubmit={submitRename(collection)}
                  onLeave={cancelEditor}
                />
              ) : (
                <div key={collection.id} data-collection-row={collection.id}>
                  <TabMenuRadioItem
                    value={toCollectionShow(collection.id)}
                    icon={<FileDirectoryIcon size={16} />}
                    label={collection.name}
                    count={counts.collections.get(collection.id) ?? 0}
                    onContextMenu={
                      isMe ? handleRowContextMenu(collection) : undefined
                    }
                    trailing={
                      isMe ? (
                        <button
                          type="button"
                          tabIndex={-1}
                          aria-label={t("item_options", {
                            name: collection.name,
                          })}
                          aria-haspopup="menu"
                          data-track="profile_collection_menu"
                          className={cn("library-collection-more", {
                            "library-collection-more--open":
                              collectionMenu?.collection.id === collection.id,
                          })}
                          onPointerDown={(event) => event.stopPropagation()}
                          onPointerUp={(event) => event.stopPropagation()}
                          onClick={(event) => {
                            event.stopPropagation();
                            const box =
                              event.currentTarget.getBoundingClientRect();
                            openCollectionMenu(collection, {
                              x: box.left,
                              y: box.bottom,
                            });
                          }}
                        >
                          <KebabHorizontalIcon size={16} />
                        </button>
                      ) : undefined
                    }
                  />
                </div>
              )
            )}
          </TabMenuRadioGroup>
          {isMe && editing === DRAFT && (
            <LibraryCollectionEditor
              inputRef={inputRef}
              initialName={draftNameRef.current}
              isDraft
              onSubmit={submitDraft}
              onLeave={cancelEditor}
            />
          )}
          {isMe && editing !== DRAFT && (
            <div data-collection-row={DRAFT}>
              <TabMenuItem
                icon={<PlusIcon size={16} />}
                label={t("new_collection")}
                tone="soft"
                track="library_new_collection"
                keepOpen
                onSelect={() => startEditing(DRAFT)}
              />
            </div>
          )}

          {(stores.length > 1 || (isPhone && filters.store)) && (
            <>
              <TabMenuSeparator />
              <TabMenuHeading>
                {t("libraries_label", { ns: "sidebar" })}
              </TabMenuHeading>
              <TabMenuRadioGroup
                value={filters.store ?? ""}
                onValueChange={(store) =>
                  onFiltersChange({
                    store:
                      !store || store === filters.store
                        ? null
                        : (store as LibraryStore),
                  })
                }
              >
                {isPhone && (
                  <TabMenuRadioItem
                    value=""
                    icon={<AppsIcon size={16} />}
                    label={t("all_games", { ns: "library" })}
                    count={counts.all}
                    keepOpen
                  />
                )}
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
        </div>
        {isMe && (
          <LibraryCollectionMenu
            menu={collectionMenu}
            onClose={() => setCollectionMenu(null)}
            onClosed={handleCollectionMenuClosed}
          />
        )}
      </TabMenu>
      <ConfirmationModal
        visible={deleting !== null}
        title={t("delete_collection_title", { ns: "library" })}
        descriptionText={t("delete_collection_description", {
          ns: "library",
          collectionName: deleting?.name ?? "",
        })}
        cancelButtonLabel={t("cancel", { ns: "sidebar" })}
        confirmButtonLabel={t("delete_collection", { ns: "library" })}
        buttonsIsDisabled={isDeleting}
        onClose={closeDeletion}
        onConfirm={() => void confirmDeletion()}
      />
    </>
  );
}
