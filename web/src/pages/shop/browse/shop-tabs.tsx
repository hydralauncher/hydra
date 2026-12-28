import { useState, type ReactNode } from "react";
import cn from "classnames";
import { motion } from "framer-motion";
import { useTranslation } from "react-i18next";
import { useFormat, useReducedMotion } from "@renderer/hooks";
import { useStuck } from "@renderer/pages/game-details/hero/use-stuck";
import { INDICATOR_SPRING } from "@renderer/pages/profile/profile-content/showcase/showcase-tabs";
import { useTabStrip } from "@renderer/pages/profile/profile-content/showcase/use-tab-strip";
import "@renderer/pages/profile/profile-content/showcase/showcase-tabs.scss";
import { SHOP_TABS, type ShopTab } from "../catalogue/shop-model";
import "./shop-tabs.scss";

interface ShopTabsProps {
  activeTab: ShopTab;
  counts: Readonly<Record<ShopTab, number>>;
  actions: ReactNode;
  onTabChange: (tab: ShopTab) => void;
}

export function ShopTabs({
  activeTab,
  counts,
  actions,
  onTabChange,
}: Readonly<ShopTabsProps>) {
  const { t, i18n } = useTranslation("shop");
  const { formatNumber } = useFormat();
  const isMotionReduced = useReducedMotion();
  const [barElement, setBarElement] = useState<HTMLDivElement | null>(null);
  const isStuck = useStuck(barElement);
  const { navRef, markCutEdges } = useTabStrip(
    `${activeTab}:${i18n.language}:${Object.values(counts).join()}`
  );

  const labels: Record<ShopTab, string> = {
    all: t("tab_all"),
    "game-widget": t("tab_game_widgets"),
    frame: t("tab_frames"),
    "hydra-widget": t("tab_hydra_widgets"),
  };

  return (
    <div
      ref={setBarElement}
      className={cn("showcase-tabs showcase-tabs--sticky shop-tabs", {
        "showcase-tabs--stuck": isStuck,
      })}
    >
      <div className="showcase-tabs__bar">
        <nav
          ref={navRef}
          className="showcase-tabs__nav"
          aria-label={t("sections")}
          onScroll={markCutEdges}
        >
          <div className="showcase-tabs__list">
            {SHOP_TABS.map((tab) => {
              const isActive = tab === activeTab;
              return (
                <button
                  key={tab}
                  type="button"
                  data-track="shop_tab"
                  className={cn("showcase-tabs__tab shop-tabs__tab", {
                    "showcase-tabs__tab--active": isActive,
                  })}
                  aria-current={isActive ? "true" : undefined}
                  onClick={() => onTabChange(tab)}
                >
                  {labels[tab]}
                  <span className="shop-tabs__count">
                    {formatNumber(counts[tab])}
                  </span>
                  {isActive && (
                    <motion.span
                      className="showcase-tabs__underline"
                      layoutId={
                        isMotionReduced ? undefined : "shop-tab-underline"
                      }
                      layoutDependency={activeTab}
                      transition={INDICATOR_SPRING}
                    />
                  )}
                </button>
              );
            })}
          </div>
        </nav>
        {actions}
      </div>
    </div>
  );
}
