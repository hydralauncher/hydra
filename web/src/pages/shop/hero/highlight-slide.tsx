import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type ComponentType,
} from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import { Button } from "@renderer/components";
import {
  CoinIcon,
  FrameMotionContext,
} from "@renderer/components/gamification";
import {
  PHONE_LAYOUT_QUERY,
  useMediaQuery,
} from "@renderer/components/sidebar/sidebar-state";
import { useFormat } from "@renderer/hooks";
import type { ShopHighlight, ShopHighlightStyle } from "@types";
import {
  isForSale,
  SHOP_KINDS,
  totalPrice,
  type ShopItem,
  type ShopTab,
} from "../catalogue/shop-model";
import { useShop } from "../shop-context";
import { ArcScene } from "./arc-scene";
import { ColumnsScene } from "./columns-scene";
import { DotsScene } from "./dots-scene";
import { GridScene } from "./grid-scene";
import type { ResolvedHighlight } from "./resolve-highlights";
import { ShowcaseScene } from "./showcase-scene";
import { StackScene } from "./stack-scene";
import type { SceneProps } from "./use-scene";

const COUNT_MARK = "{count}";
const MIN_ART_WIDTH = 640;

const SCENES: Readonly<
  Record<ShopHighlightStyle, ComponentType<Readonly<SceneProps>>>
> = {
  stack: StackScene,
  dots: DotsScene,
  grid: GridScene,
  arc: ArcScene,
  columns: ColumnsScene,
  showcase: ShowcaseScene,
};

const contentsTab = (items: readonly ShopItem[]): ShopTab =>
  SHOP_KINDS.find((kind) => items.every((item) => item.kind === kind)) ?? "all";

const singleGame = (items: readonly ShopItem[]) => {
  const [{ game }] = items;
  return game && items.every((item) => item.game === game) ? game : null;
};

interface HighlightActionsProps {
  highlight: ShopHighlight;
  items: readonly ShopItem[];
  onTabChange: (tab: ShopTab) => void;
}

function HighlightActions({
  highlight: { action, buttonLabel, showPrice },
  items,
  onTabChange,
}: Readonly<HighlightActionsProps>) {
  const { t } = useTranslation("shop");
  const { formatNumber } = useFormat();
  const { games, inCart, isBusy, addToCart, openCart, openItem, showGame } =
    useShop();

  if (action.type === "cart") {
    const wanted = items.filter(isForSale);
    const missing = wanted.filter(({ id }) => !inCart.has(id));
    const game = singleGame(items);
    const label = wanted.length > 0 ? buttonLabel : t("own_all");

    return (
      <>
        {label && (
          <Button
            data-track="shop_hero"
            disabled={isBusy || wanted.length === 0}
            onClick={(event) => {
              if (missing.length === 0) {
                openCart();
                return;
              }
              const box = event.currentTarget.getBoundingClientRect();
              addToCart(missing, {
                x: event.clientX || box.left + box.width / 2,
                y: event.clientY || box.top + box.height / 2,
              });
            }}
          >
            {label}
          </Button>
        )}
        <Button
          theme="outline"
          data-track="shop_hero"
          onClick={() =>
            game ? showGame(game) : onTabChange(contentsTab(items))
          }
        >
          {t("see_inside")}
        </Button>
      </>
    );
  }

  const item =
    action.type === "item"
      ? items.find(({ id }) => id === action.target)
      : undefined;
  const isGone =
    (action.type === "item" && !item) ||
    (action.type === "game" && !games.has(action.target));
  if (isGone || !buttonLabel) return null;

  const open = () => {
    if (item) openItem(item);
    else if (action.type === "game") showGame(action.target);
    else if (action.type === "tab") onTabChange(action.target);
  };

  return (
    <Button data-track="shop_hero" onClick={open}>
      {buttonLabel}
      {showPrice && item && isForSale(item) && (
        <>
          <CoinIcon />
          {formatNumber(item.price)}
        </>
      )}
    </Button>
  );
}

interface BackgroundProps {
  background: NonNullable<ShopHighlight["background"]>;
  isPlaying: boolean;
}

function Background({
  background: { url, type },
  isPlaying,
}: Readonly<BackgroundProps>) {
  const videoRef = useRef<HTMLVideoElement>(null);
  const [hasFailed, setHasFailed] = useState(false);

  useEffect(() => {
    if (isPlaying) videoRef.current?.play().catch(() => undefined);
    else videoRef.current?.pause();
  }, [isPlaying]);

  if (hasFailed) return null;

  const media = {
    className: "shop-hero__media",
    src: url,
    onError: () => setHasFailed(true),
  };

  return (
    <div className="shop-hero__background" aria-hidden="true">
      {type === "VIDEO" ? (
        <video
          {...media}
          ref={videoRef}
          muted
          loop
          playsInline
          disablePictureInPicture
          tabIndex={-1}
        />
      ) : (
        <img {...media} alt="" draggable={false} />
      )}
    </div>
  );
}

interface HighlightSlideProps extends ResolvedHighlight {
  isActive: boolean;
  isMoving: boolean;
  isMounted: boolean;
  width: number;
  onTabChange: (tab: ShopTab) => void;
}

export function HighlightSlide({
  highlight,
  items,
  sceneItems,
  isActive,
  isMoving,
  isMounted,
  width,
  onTabChange,
}: Readonly<HighlightSlideProps>) {
  const { formatNumber } = useFormat();
  const { style, title, iconUrl, background, action, showPrice } = highlight;
  const isPhone = useMediaQuery(PHONE_LAYOUT_QUERY);
  const Scene = SCENES[style];
  const isPlaying = isActive && isMoving;
  const total = useMemo(() => totalPrice(items.filter(isForSale)), [items]);
  const withCount = (text: string) =>
    text.replaceAll(COUNT_MARK, formatNumber(items.length));

  return (
    <div
      className={cn("shop-hero__slide", `shop-hero__slide--${style}`, {
        "shop-hero__slide--active": isActive,
        "shop-hero__slide--media": background,
      })}
      inert={!isActive}
    >
      {isMounted && background && (
        <Background
          key={background.url}
          background={background}
          isPlaying={isPlaying}
        />
      )}
      <div className="shop-hero__pattern" aria-hidden="true" />
      <div className="shop-hero__glow" aria-hidden="true" />
      <div className="shop-hero__art" aria-hidden="true">
        {isMounted && !isPhone && width >= MIN_ART_WIDTH && Scene && (
          <FrameMotionContext.Provider value={isPlaying}>
            <Scene isActive={isPlaying} width={width} items={sceneItems} />
          </FrameMotionContext.Provider>
        )}
      </div>
      <div className="shop-hero__content">
        <div className="shop-hero__text">
          {(highlight.kicker || iconUrl) && (
            <span className="shop-hero__kicker">
              {iconUrl && <img src={iconUrl} alt="" draggable={false} />}
              <span>{withCount(highlight.kicker)}</span>
            </span>
          )}
          <h2 title={title}>{title}</h2>
          {highlight.text && <p>{withCount(highlight.text)}</p>}
          {action.type === "cart" && showPrice && total > 0 && (
            <span className="shop-hero__price">
              <CoinIcon />
              {formatNumber(total)}
            </span>
          )}
        </div>
        <div className="shop-hero__actions">
          <HighlightActions
            highlight={highlight}
            items={items}
            onTabChange={onTabChange}
          />
        </div>
      </div>
    </div>
  );
}
