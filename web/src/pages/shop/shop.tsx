import {
  useCallback,
  useDeferredValue,
  useMemo,
  useRef,
  useState,
} from "react";
import { useTranslation } from "react-i18next";
import { Navigate } from "react-router";
import cn from "classnames";
import { userProfileContext } from "@renderer/context";
import {
  Feature,
  useAppSelector,
  useFeature,
  useGamificationProgress,
  useToast,
  useUserDetails,
} from "@renderer/hooks";
import { useDocumentTitle } from "@renderer/hooks/use-document-title";
import { TabFailure } from "@renderer/pages/profile/profile-content/showcase/tab-failure";
import { TabSkeleton } from "@renderer/pages/profile/profile-content/showcase/tab-skeleton";
import { ToolbarSearch } from "@renderer/pages/profile/profile-content/showcase/tab-toolbar";
import { addWidget } from "@renderer/pages/profile/profile-widgets/add/add-widget";
import { getWidgetPreviewUrl } from "@renderer/pages/profile/profile-widgets/registry/widget-previews";
import type { UserDetails } from "@types";
import { ShopFilters, type GameOption } from "./browse/shop-filters";
import { ShopHome } from "./browse/shop-home";
import { ShopResults } from "./browse/shop-results";
import { ShopTabs, tabId } from "./browse/shop-tabs";
import { CartButton } from "./cart/cart-button";
import { flyToCart, type Point } from "./cart/cart-flight";
import { CheckoutModal } from "./cart/checkout-modal";
import { useShopCart } from "./cart/use-shop-cart";
import {
  filterItems,
  SHOP_TABS,
  totalPrice,
  type ShopFilters as Filters,
  type ShopItem,
  type ShopTab,
} from "./catalogue/shop-model";
import { useShopFrames } from "./catalogue/use-shop-frames";
import { useShopHighlights } from "./catalogue/use-shop-highlights";
import { useShopItems } from "./catalogue/use-shop-items";
import { useShopWidgets } from "./catalogue/use-shop-widgets";
import { useShopProfile } from "./catalogue/use-shop-profile";
import { ShopHero } from "./hero/shop-hero";
import { ItemModal } from "./item/item-modal";
import { ShopContext, type ShopContextValue } from "./shop-context";
import "./shop.scss";

const SKELETON_CARDS = 8;
const PANEL_ID = "shop-panel";
const CART_BUMP_CLASS = "shop-cart-button--bump";

const DEFAULT_FILTERS: Filters = {
  tab: "all",
  game: null,
  search: "",
  showOwned: false,
  sort: "featured",
};

export default function Shop() {
  const { t } = useTranslation("shop");
  useDocumentTitle(t("user_profile:shop"));
  const { userDetails } = useUserDetails();
  const isEnabled = useAppSelector(
    (state) => state.gamification.isEnabled && state.gamification.isShopEnabled
  );
  const areFeaturesLoaded = useAppSelector(
    (state) => state.gamification.areFeaturesLoaded
  );

  if (!isEnabled) return areFeaturesLoaded ? <Navigate to="/" replace /> : null;
  if (!userDetails) return null;

  return <ShopWithProfile key={userDetails.id} userDetails={userDetails} />;
}

function ShopWithProfile({
  userDetails,
}: Readonly<{ userDetails: UserDetails }>) {
  const userId = userDetails.id;
  const context = useShopProfile(userId);

  return (
    <userProfileContext.Provider value={context}>
      <ShopContent userDetails={userDetails} />
    </userProfileContext.Provider>
  );
}

function ShopContent({ userDetails }: Readonly<{ userDetails: UserDetails }>) {
  const { t } = useTranslation("shop");
  const userId = userDetails.id;
  const { showSuccessToast, showErrorToast, showWarningToast } = useToast();
  const { isFeatureEnabled, isFeaturesSettled } = useFeature();
  const { progress } = useGamificationProgress();
  const coins = progress?.coins ?? null;
  const frames = useShopFrames();
  const widgets = useShopWidgets(
    userId,
    isFeatureEnabled(Feature.ProfileLayout)
  );
  const { items, games, areSavesKnown } = useShopItems(
    frames.collections,
    widgets.overview,
    widgets.widgetTypes
  );
  const highlights = useShopHighlights();
  const { lines, inCart, add, remove } = useShopCart(userId, items);

  const [filters, setFilters] = useState(DEFAULT_FILTERS);
  const [slideFrom, setSlideFrom] = useState<"left" | "right" | null>(null);
  const [openId, setOpenId] = useState<string | null>(null);
  const [isCheckoutOpen, setIsCheckoutOpen] = useState(false);
  const [isBusy, setIsBusy] = useState(false);
  const isBusyRef = useRef(false);
  const cartRef = useRef<HTMLButtonElement>(null);
  const contentRef = useRef<HTMLDivElement>(null);
  const openItem = items.find(({ id }) => id === openId) ?? null;

  const updateFilters = useCallback(
    (update: Partial<Filters>) =>
      setFilters((current) => ({ ...current, ...update })),
    []
  );

  const scrollToContent = useCallback((isFromAbove: boolean) => {
    const content = contentRef.current;
    const tabs = content?.previousElementSibling;
    if (!content || !tabs) return;
    const stuckBottom =
      Number.parseFloat(getComputedStyle(tabs).top) + tabs.clientHeight;
    const top = content.getBoundingClientRect().top - stuckBottom;
    if (top < 0 || isFromAbove) window.scrollBy({ top, behavior: "instant" });
  }, []);

  const changeTab = useCallback(
    (tab: ShopTab) => {
      setFilters((current) => {
        const from = SHOP_TABS.indexOf(current.tab);
        const to = SHOP_TABS.indexOf(tab);
        if (from !== to) setSlideFrom(to > from ? "right" : "left");
        return {
          ...current,
          tab,
          game: tab === "hydra-widget" ? null : current.game,
        };
      });
      scrollToContent(false);
    },
    [scrollToContent]
  );

  const openTab = useCallback(
    (tab: ShopTab) => {
      changeTab(tab);
      setFilters(({ showOwned }) => ({ ...DEFAULT_FILTERS, showOwned, tab }));
      scrollToContent(true);
    },
    [changeTab, scrollToContent]
  );

  const showGame = useCallback(
    (slug: string) => {
      setFilters({ ...DEFAULT_FILTERS, game: slug });
      scrollToContent(true);
    },
    [scrollToContent]
  );

  const runOnce = useCallback(async (task: () => Promise<void>) => {
    if (isBusyRef.current) return;
    isBusyRef.current = true;
    setIsBusy(true);
    try {
      await task();
    } finally {
      isBusyRef.current = false;
      setIsBusy(false);
    }
  }, []);

  const addToCart = useCallback(
    (added: readonly ShopItem[], from: Point) => {
      const cart = cartRef.current;
      const [item] = added;
      if (!item) return;
      for (const { id } of added) add(id);
      showSuccessToast(
        added.length === 1
          ? t("cart_added", { name: item.name })
          : t("cart_added_many", { count: added.length }),
        t("cart_added_text")
      );
      if (!cart) return;
      const bump = () => {
        cart.classList.remove(CART_BUMP_CLASS);
        cart.getBoundingClientRect();
        cart.classList.add(CART_BUMP_CLASS);
      };
      const previewUrl =
        item.kind === "frame"
          ? null
          : getWidgetPreviewUrl(item.widget, item.game);
      flyToCart(item, added.length, previewUrl, from, cart, bump);
    },
    [add, showSuccessToast, t]
  );

  const { purchase, equip: equipFrame } = frames;

  const buy = useCallback(
    (wanted: readonly ShopItem[]) =>
      runOnce(async () => {
        const bought: ShopItem[] = [];
        let problem: string | null = null;
        for (const item of wanted) {
          if (item.kind !== "frame") continue;
          const outcome = await purchase(item.frame.key);
          if (outcome === "bought") {
            bought.push(item);
            remove(item.id);
            continue;
          }
          if (outcome === "unavailable") remove(item.id);
          problem = t(`problem_${outcome}`, { name: item.name });
          if (outcome !== "unavailable") break;
        }
        if (problem) {
          showErrorToast(
            bought.length > 0
              ? t("bought_some", { count: bought.length, total: wanted.length })
              : t("not_bought"),
            problem
          );
          return;
        }
        setIsCheckoutOpen(false);
        showSuccessToast(
          bought.length === 1
            ? t("bought_one", { name: bought[0].name })
            : t("bought_many", { count: bought.length }),
          t("bought_text")
        );
      }),
    [purchase, remove, runOnce, showErrorToast, showSuccessToast, t]
  );

  const equip = useCallback(
    (key: string | null) =>
      runOnce(async () => {
        const outcome = await equipFrame(key);
        if (outcome === "equipped") {
          showSuccessToast(t("frame_equipped"), t("frame_shows_on"));
        } else if (outcome === "removed") {
          showSuccessToast(t("frame_removed"));
        } else {
          showErrorToast(t("equip_failed"));
        }
      }),
    [equipFrame, runOnce, showErrorToast, showSuccessToast, t]
  );

  const { refresh: refreshWidgets } = widgets;
  const placeWidget = useCallback(
    (item: ShopItem) =>
      runOnce(async () => {
        if (item.kind === "frame") return;
        const { status } = await addWidget(
          item.widget,
          {},
          () => void refreshWidgets()
        );
        if (status === "added") setOpenId(null);
        await refreshWidgets();
      }),
    [refreshWidgets, runOnce]
  );

  const deferredSearch = useDeferredValue(filters.search);
  const { tab, game, showOwned, sort } = filters;
  const shown = useMemo(
    () =>
      filterItems(items, {
        tab,
        game,
        showOwned,
        sort,
        search: deferredSearch,
      }),
    [deferredSearch, game, items, showOwned, sort, tab]
  );
  const counts = useMemo(() => {
    const count = (target: ShopTab) =>
      filterItems(items, { ...DEFAULT_FILTERS, showOwned, tab: target }).length;
    return {
      all: count("all"),
      "game-widget": count("game-widget"),
      frame: count("frame"),
      "hydra-widget": count("hydra-widget"),
    };
  }, [items, showOwned]);
  const gameOptions = useMemo<GameOption[]>(
    () =>
      [...games.values()]
        .map((option) => ({
          game: option,
          count: filterItems(items, {
            ...DEFAULT_FILTERS,
            showOwned,
            tab,
            game: option.slug,
          }).length,
        }))
        .filter((option) => option.count > 0 || option.game.slug === game),
    [game, games, items, showOwned, tab]
  );

  const isHome =
    tab === "all" && !game && !deferredSearch.trim() && sort === "featured";
  const isEverythingOwned =
    !showOwned &&
    shown.length === 0 &&
    filterItems(items, {
      tab,
      game,
      sort,
      search: deferredSearch,
      showOwned: true,
    }).length > 0;
  const isLoading =
    !isFeaturesSettled ||
    frames.status === "loading" ||
    highlights === null ||
    widgets.status === "loading";
  const hasFailed = frames.status === "failed" && items.length === 0;
  const searchPlaceholders: Record<ShopTab, string> = {
    all: t("search_all"),
    "game-widget": t("search_game_widgets"),
    frame: t("search_frames"),
    "hydra-widget": t("search_hydra_widgets"),
  };

  const clearFilters = () =>
    setFilters((current) => ({ ...DEFAULT_FILTERS, tab: current.tab }));

  const showOwnedItems = () => updateFilters({ showOwned: true });

  const isCartEmpty = lines.length === 0;
  const backToShop = () => {
    setSlideFrom(null);
    setFilters(DEFAULT_FILTERS);
  };
  const openCart = useCallback(() => {
    if (isCartEmpty) showWarningToast(t("cart_empty"), t("cart_empty_text"));
    else setIsCheckoutOpen(true);
  }, [isCartEmpty, showWarningToast, t]);

  const context = useMemo<ShopContextValue>(
    () => ({
      items,
      games,
      overview: widgets.overview,
      profile: userDetails,
      areSavesKnown,
      coins,
      inCart,
      isBusy,
      openItem: ({ id }) => setOpenId(id),
      addToCart,
      openCart,
      removeFromCart: remove,
      buy,
      equip,
      addWidget: placeWidget,
      showGame,
    }),
    [
      addToCart,
      areSavesKnown,
      buy,
      coins,
      equip,
      games,
      inCart,
      isBusy,
      items,
      openCart,
      placeWidget,
      remove,
      showGame,
      userDetails,
      widgets.overview,
    ]
  );

  let content = (
    <TabSkeleton
      count={SKELETON_CARDS}
      className="shop__skeleton"
      shapeClassName="shop__skeleton-card"
    />
  );
  if (!isLoading && hasFailed) {
    content = (
      <TabFailure
        title={t("load_failed")}
        onRetry={() => {
          frames.retry();
          widgets.retry();
        }}
      />
    );
  } else if (!isLoading) {
    content = isHome ? (
      <ShopHome
        items={shown}
        isEverythingOwned={isEverythingOwned}
        onShowOwned={showOwnedItems}
        onTabChange={openTab}
      />
    ) : (
      <ShopResults
        items={shown}
        filters={filters}
        isEverythingOwned={isEverythingOwned}
        onBack={backToShop}
        onClear={clearFilters}
        onShowOwned={showOwnedItems}
      />
    );
  }

  return (
    <ShopContext.Provider value={context}>
      <div className="shop">
        {isLoading ? (
          <div className="shop__hero-skeleton" />
        ) : (
          <ShopHero
            highlights={highlights}
            isPaused={openItem !== null || isCheckoutOpen}
            onTabChange={openTab}
          />
        )}
        <div className="shop__bar">
          <ShopTabs
            panelId={PANEL_ID}
            activeTab={tab}
            counts={counts}
            actions={
              <>
                <ToolbarSearch
                  value={filters.search}
                  placeholder={searchPlaceholders[tab]}
                  isDisabled={isLoading || hasFailed}
                  onChange={(search) => updateFilters({ search })}
                />
                <CartButton
                  ref={cartRef}
                  count={lines.length}
                  total={totalPrice(lines)}
                  onClick={openCart}
                />
              </>
            }
            onTabChange={changeTab}
          />
          {!isLoading && !hasFailed && (
            <ShopFilters
              filters={filters}
              gameOptions={gameOptions}
              resultCount={isHome ? null : shown.length}
              onFiltersChange={updateFilters}
              onClear={clearFilters}
            />
          )}
        </div>
        <div
          ref={contentRef}
          id={PANEL_ID}
          role="tabpanel"
          aria-labelledby={tabId(tab)}
          className="showcase-tab shop__body"
        >
          {!isLoading && !hasFailed && (
            <>
              {frames.status === "failed" && (
                <TabFailure
                  isLine
                  title={t("frames_failed")}
                  onRetry={frames.retry}
                />
              )}
              {widgets.status === "failed" && (
                <TabFailure
                  isLine
                  title={t("widgets_failed")}
                  onRetry={widgets.retry}
                />
              )}
            </>
          )}
          <div
            key={tab}
            className={cn("shop__content", {
              [`shop__content--from-${slideFrom}`]: slideFrom,
            })}
          >
            {content}
          </div>
        </div>
      </div>
      <ItemModal
        item={openItem}
        userId={userId}
        onClose={() => setOpenId(null)}
      />
      <CheckoutModal
        visible={isCheckoutOpen}
        lines={lines}
        userId={userId}
        onClose={() => setIsCheckoutOpen(false)}
      />
    </ShopContext.Provider>
  );
}
