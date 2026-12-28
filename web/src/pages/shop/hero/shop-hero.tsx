import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import { Button } from "@renderer/components";
import { CoinIcon, FramedAvatar } from "@renderer/components/gamification";
import { useFormat } from "@renderer/hooks";
import { useWidgetPreviewUrls } from "@renderer/pages/profile/profile-widgets/registry/widget-previews";
import type { StatsGame } from "@renderer/pages/profile/profile-widgets/registry/widget-registry";
import type {
  ShopFrameItem,
  ShopItem,
  ShopTab,
  ShopWidgetItem,
} from "../catalogue/shop-model";
import { useShop } from "../shop-context";
import { ArcScene } from "./arc-scene";
import { DotsScene } from "./dots-scene";
import { GridScene } from "./grid-scene";
import { MarqueeScene } from "./marquee-scene";
import { StackScene } from "./stack-scene";
import "./shop-hero.scss";
import "./scenes.scss";

const WEEK_MS = 7 * 24 * 60 * 60 * 1000;
const WEEK_FRAME_AVATAR_PX = 158;
const STACK_CARDS = 8;
const ARC_CARDS = 18;
const DOT_CARDS = 8;
const GRID_CARDS = 11;
const MARQUEE_CARDS = 12;
const SPOTLIGHT: StatsGame = "hades";

interface Slide {
  id: string;
  kicker: string;
  title: string;
  text: string;
  button: ReactNode;
  onOpen: () => void;
  art: (isActive: boolean, width: number) => ReactNode;
  hasGlow?: boolean;
}

const isWidget = (item: ShopItem): item is ShopWidgetItem =>
  item.kind !== "frame";

const isFrame = (item: ShopItem): item is ShopFrameItem =>
  item.kind === "frame";

const mixGames = (widgets: readonly ShopWidgetItem[]) => {
  const groups = new Map<string, ShopWidgetItem[]>();
  for (const widget of widgets) {
    const key = widget.game ?? "";
    const group = groups.get(key);
    if (group) group.push(widget);
    else groups.set(key, [widget]);
  }
  const lists = [...groups.values()];
  const longest = Math.max(0, ...lists.map(({ length }) => length));
  return Array.from({ length: longest }, (_, index) =>
    lists.flatMap((list) => list[index] ?? [])
  ).flat();
};

const toPreview = ({ widget, game }: ShopWidgetItem) => ({
  type: widget,
  game: (game ?? undefined) as StatsGame | undefined,
});

interface ShopHeroProps {
  isPaused: boolean;
  onTabChange: (tab: ShopTab) => void;
}

export function ShopHero({ isPaused, onTabChange }: Readonly<ShopHeroProps>) {
  const { t } = useTranslation("shop");
  const { formatNumber } = useFormat();
  const { items, games, profile, openItem, showGame } = useShop();
  const heroRef = useRef<HTMLElement>(null);
  const [width, setWidth] = useState(0);
  const [isInView, setIsInView] = useState(true);
  const [{ active, previous }, setSlide] = useState({ active: 0, previous: 0 });

  useEffect(() => {
    const hero = heroRef.current;
    if (!hero) return undefined;
    const resize = new ResizeObserver(([entry]) =>
      setWidth(Math.round(entry.contentRect.width))
    );
    const view = new IntersectionObserver(([entry]) =>
      setIsInView(entry.isIntersecting)
    );
    resize.observe(hero);
    view.observe(hero);
    return () => {
      resize.disconnect();
      view.disconnect();
    };
  }, []);

  const { gamePreviews, spotlightPreviews, hydraPreviews } = useMemo(() => {
    const widgets = items.filter(isWidget);
    const ofGames = widgets.filter(({ game }) => game !== null);
    return {
      gamePreviews: mixGames(ofGames).map(toPreview),
      spotlightPreviews: ofGames
        .filter(({ game }) => game === SPOTLIGHT)
        .map(toPreview),
      hydraPreviews: widgets.filter(({ game }) => game === null).map(toPreview),
    };
  }, [items]);
  const gameUrls = useWidgetPreviewUrls(gamePreviews);
  const spotlightUrls = useWidgetPreviewUrls(spotlightPreviews);
  const hydraUrls = useWidgetPreviewUrls(hydraPreviews);
  const dotUrls = useMemo(() => gameUrls.slice(0, DOT_CARDS), [gameUrls]);

  const frames = items.filter(isFrame);
  const weekFrame = frames[Math.floor(Date.now() / WEEK_MS) % frames.length];
  const spotlight = games.get(SPOTLIGHT);

  const showGameWidgets = () => onTabChange("game-widget");
  const slides: Slide[] = [];
  if (gameUrls.length > 0) {
    slides.push({
      id: "stack",
      kicker: t("hero_stack_kicker", { count: gameUrls.length }),
      title: t("hero_stack_title"),
      text: t("hero_stack_text"),
      button: t("browse_game_widgets"),
      onOpen: showGameWidgets,
      art: (isActive, room) => (
        <StackScene
          isActive={isActive}
          width={room}
          urls={gameUrls.slice(0, STACK_CARDS)}
        />
      ),
    });
    slides.push({
      id: "dots",
      kicker: t("hero_dots_kicker"),
      title: t("hero_dots_title"),
      text: t("hero_dots_text"),
      button: t("browse_game_widgets"),
      onOpen: showGameWidgets,
      art: (isActive, room) => (
        <DotsScene isActive={isActive} width={room} urls={dotUrls} />
      ),
    });
  }
  if (spotlight && spotlightUrls.length > 0) {
    slides.push({
      id: "spotlight",
      kicker: t("kicker_game_widgets", { game: spotlight.name }),
      title: t("hero_hades_title"),
      text: t("hero_hades_text", { count: spotlightUrls.length }),
      button: t("hero_hades_button"),
      onOpen: () => showGame(SPOTLIGHT),
      art: (isActive) => (
        <MarqueeScene
          isActive={isActive}
          urls={spotlightUrls.slice(0, MARQUEE_CARDS)}
        />
      ),
    });
  }
  if (hydraUrls.length > 0) {
    slides.push({
      id: "grid",
      kicker: t("hero_grid_kicker", { count: hydraUrls.length }),
      title: t("hero_grid_title"),
      text: t("hero_grid_text"),
      button: t("browse_hydra_widgets"),
      onOpen: () => onTabChange("hydra-widget"),
      art: (isActive, room) => (
        <GridScene
          isActive={isActive}
          width={room}
          urls={hydraUrls.slice(0, GRID_CARDS)}
        />
      ),
    });
  }
  if (weekFrame) {
    slides.push({
      id: "frame",
      kicker: t("hero_frame_kicker", {
        collection: weekFrame.collection.title,
      }),
      title: weekFrame.name,
      text: t("hero_frame_text", { author: weekFrame.collection.author.name }),
      button: weekFrame.isOwned ? (
        t("see_frame")
      ) : (
        <>
          {t("see_frame")}
          <CoinIcon />
          {formatNumber(weekFrame.price ?? 0)}
        </>
      ),
      onOpen: () => openItem(weekFrame),
      art: () => (
        <div className="shop-scene shop-scene--frame">
          <FramedAvatar
            size={WEEK_FRAME_AVATAR_PX}
            frame={weekFrame.frame}
            src={profile.profileImageUrl}
            alt=""
          />
        </div>
      ),
    });
  }
  if (gameUrls.length > 0) {
    slides.push({
      id: "arc",
      kicker: t("hero_arc_kicker"),
      title: t("hero_arc_title"),
      text: t("hero_arc_text"),
      button: t("browse_game_widgets"),
      onOpen: showGameWidgets,
      hasGlow: true,
      art: (isActive, room) => (
        <ArcScene
          isActive={isActive}
          width={room}
          urls={gameUrls.slice(0, ARC_CARDS)}
        />
      ),
    });
    slides.push({
      id: "save",
      kicker: t("hero_save_kicker"),
      title: t("hero_save_title"),
      text: t("hero_save_text"),
      button: t("browse_game_widgets"),
      onOpen: showGameWidgets,
      art: (isActive) => (
        <MarqueeScene
          isActive={isActive}
          urls={gameUrls.slice(-MARQUEE_CARDS)}
        />
      ),
    });
  }

  const shown = slides.length ? active % slides.length : 0;
  const show = useCallback(
    (index: number) =>
      setSlide((current) => ({ active: index, previous: current.active })),
    []
  );

  if (slides.length === 0) return null;

  const isMoving = !isPaused && isInView;

  return (
    <section
      ref={heroRef}
      className="shop-hero"
      aria-roledescription="carousel"
      aria-label={t("hero_label")}
    >
      {slides.map((slide, index) => {
        const isActive = index === shown;
        return (
          <div
            key={slide.id}
            className={cn("shop-hero__slide", {
              "shop-hero__slide--active": isActive,
              "shop-hero__slide--glow": slide.hasGlow,
            })}
            inert={!isActive}
          >
            <div className="shop-hero__art" aria-hidden="true">
              {width > 0 &&
                (isActive || index === previous) &&
                slide.art(isActive && isMoving, width)}
            </div>
            <div className="shop-hero__content">
              <div className="shop-hero__text">
                <span className="shop-hero__kicker">{slide.kicker}</span>
                <h2>{slide.title}</h2>
                <p>{slide.text}</p>
              </div>
              <Button data-track="shop_hero" onClick={slide.onOpen}>
                {slide.button}
              </Button>
            </div>
          </div>
        );
      })}
      {slides.length > 1 && (
        <div className="shop-hero__dots">
          {slides.map((slide, index) => (
            <button
              key={slide.id}
              type="button"
              title={slide.title}
              aria-label={slide.title}
              aria-current={index === shown ? "true" : undefined}
              onClick={() => show(index)}
            >
              <span>
                {index === shown && (
                  <i
                    key={active}
                    style={{
                      animationPlayState: isMoving ? "running" : "paused",
                    }}
                    onAnimationEnd={() => show((shown + 1) % slides.length)}
                  />
                )}
              </span>
            </button>
          ))}
        </div>
      )}
    </section>
  );
}
