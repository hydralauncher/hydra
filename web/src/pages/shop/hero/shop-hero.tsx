import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import type { ShopHighlight } from "@types";
import type { ShopTab } from "../catalogue/shop-model";
import { useShop } from "../shop-context";
import { HighlightSlide } from "./highlight-slide";
import { resolveHighlights } from "./resolve-highlights";
import "./shop-hero.scss";
import "./scenes.scss";

interface ShopHeroProps {
  highlights: readonly ShopHighlight[];
  isPaused: boolean;
  onTabChange: (tab: ShopTab) => void;
}

export function ShopHero({
  highlights,
  isPaused,
  onTabChange,
}: Readonly<ShopHeroProps>) {
  const { t } = useTranslation("shop");
  const { items } = useShop();
  const [hero, setHero] = useState<HTMLElement | null>(null);
  const [width, setWidth] = useState(0);
  const [isInView, setIsInView] = useState(true);
  const [{ active, previous }, setSlide] = useState({ active: 0, previous: 0 });

  useEffect(() => {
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
  }, [hero]);

  const slides = useMemo(
    () => resolveHighlights(highlights, items),
    [highlights, items]
  );

  const show = useCallback((index: number) => {
    setSlide((current) => ({ active: index, previous: current.active }));
  }, []);

  if (slides.length === 0) return null;

  const shown = active % slides.length;
  const isMoving = !isPaused && isInView;

  return (
    <section
      ref={setHero}
      className="shop-hero"
      aria-roledescription="carousel"
      aria-label={t("hero_label")}
    >
      {slides.map((slide, index) => (
        <HighlightSlide
          key={slide.highlight.id}
          {...slide}
          isActive={index === shown}
          isMounted={index === shown || index === previous}
          isMoving={isMoving}
          width={width}
          onTabChange={onTabChange}
        />
      ))}
      {slides.length > 1 && (
        <div className="shop-hero__dots">
          {slides.map(({ highlight: { id, title } }, index) => (
            <button
              key={id}
              type="button"
              title={title}
              aria-label={title}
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
