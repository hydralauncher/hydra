import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { levelDBService } from "@renderer/services/leveldb.service";
import { orderBy } from "lodash-es";
import { Link } from "react-router";

import Skeleton, { SkeletonTheme } from "react-loading-skeleton";

import { GameCard, Hero } from "@renderer/components";
import type { DownloadSource, ShopAssets } from "@types";

import flameIconAnimated from "@renderer/assets/icons/flame-animated.gif";

import { ensureArray } from "@renderer/helpers";
import { useDocumentTitle } from "@renderer/hooks/use-document-title";
import { CatalogueCategory } from "@shared";
import "./home.scss";

import { bridge } from "@renderer/platform";

const categories = Object.values(CatalogueCategory);

export default function Home() {
  const { t } = useTranslation("home");
  useDocumentTitle(t("sidebar:home"));

  const [isLoading, setIsLoading] = useState(false);
  const tabRefs = useRef<Partial<Record<CatalogueCategory, HTMLButtonElement>>>(
    {}
  );

  const [currentCatalogueCategory, setCurrentCatalogueCategory] = useState(
    CatalogueCategory.Hot
  );

  const [catalogue, setCatalogue] = useState<
    Record<CatalogueCategory, ShopAssets[]>
  >({
    [CatalogueCategory.Hot]: [],
    [CatalogueCategory.Weekly]: [],
    [CatalogueCategory.Achievements]: [],
  });

  const getCatalogue = useCallback(async (category: CatalogueCategory) => {
    try {
      setCurrentCatalogueCategory(category);
      setIsLoading(true);

      const sources = (await levelDBService.values(
        "downloadSources"
      )) as DownloadSource[];
      const downloadSources = orderBy(sources, "createdAt", "desc");

      const params = {
        take: 12,
        skip: 0,
        downloadSourceIds: downloadSources.map((source) => source.id),
      };

      const catalogue = await bridge.hydraApi.get<ShopAssets[]>(
        `/catalogue/${category}`,
        {
          params,
          needsAuth: false,
        }
      );

      setCatalogue((prev) => ({
        ...prev,
        [category]: ensureArray<ShopAssets>(
          catalogue,
          `/catalogue/${category}`
        ),
      }));
    } finally {
      setIsLoading(false);
    }
  }, []);

  const handleCategoryClick = (category: CatalogueCategory) => {
    if (category !== currentCatalogueCategory) {
      getCatalogue(category);
    }
  };

  // Arrow keys move between tabs (WAI-ARIA tabs pattern); only the selected
  // tab is in the Tab order.
  const handleTabKeyDown = (event: React.KeyboardEvent<HTMLButtonElement>) => {
    const index = categories.indexOf(currentCatalogueCategory);
    let nextIndex: number | null = null;

    if (event.key === "ArrowRight") nextIndex = (index + 1) % categories.length;
    if (event.key === "ArrowLeft")
      nextIndex = (index - 1 + categories.length) % categories.length;
    if (event.key === "Home") nextIndex = 0;
    if (event.key === "End") nextIndex = categories.length - 1;
    if (nextIndex === null) return;

    event.preventDefault();
    const nextCategory = categories[nextIndex];
    handleCategoryClick(nextCategory);
    tabRefs.current[nextCategory]?.focus();
  };

  useEffect(() => {
    setIsLoading(true);
    getCatalogue(CatalogueCategory.Hot);
  }, [getCatalogue]);

  return (
    <SkeletonTheme baseColor="#1c1c1c" highlightColor="#444">
      <section className="home__content">
        <Hero />

        <div className="home__header">
          <div
            className="home__tabs"
            role="tablist"
            aria-label={t("sidebar:catalogue")}
          >
            {categories.map((category) => {
              const isSelected = category === currentCatalogueCategory;

              return (
                <button
                  data-track="home_tab"
                  key={category}
                  ref={(element) => {
                    if (element) tabRefs.current[category] = element;
                  }}
                  type="button"
                  role="tab"
                  id={`home-tab-${category}`}
                  aria-selected={isSelected}
                  aria-controls="home-tab-panel"
                  tabIndex={isSelected ? 0 : -1}
                  className="home__tab"
                  onClick={() => handleCategoryClick(category)}
                  onKeyDown={handleTabKeyDown}
                >
                  {t(category)}
                </button>
              );
            })}
          </div>

          <Link
            data-track="home_see_all"
            to="/catalogue"
            className="home__see-all"
          >
            {t("see_all_in_catalogue")}
            <span aria-hidden="true">→</span>
          </Link>
        </div>

        <div
          id="home-tab-panel"
          role="tabpanel"
          aria-labelledby={`home-tab-${currentCatalogueCategory}`}
          className="home__panel"
        >
          <h2 className="home__title">
            {currentCatalogueCategory === CatalogueCategory.Hot && (
              <span className="home__title-icon">
                <img
                  src={flameIconAnimated}
                  alt=""
                  className="home__title-flame-icon"
                />
              </span>
            )}

            {t(currentCatalogueCategory)}
          </h2>

          <div className="home__cards" aria-busy={isLoading}>
            {isLoading
              ? Array.from({ length: 12 }).map((_, index) => (
                  <Skeleton key={index} className="home__card-skeleton" />
                ))
              : catalogue[currentCatalogueCategory].map((result) => (
                  <GameCard key={result.objectId} game={result} />
                ))}
          </div>
        </div>
      </section>
    </SkeletonTheme>
  );
}
