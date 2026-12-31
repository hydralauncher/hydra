import type { KeyboardEvent, ReactNode } from "react";
import cn from "classnames";
import { motion } from "framer-motion";
import { useTranslation } from "react-i18next";
import { useFormat } from "@renderer/hooks";
import { INDICATOR_SPRING } from "@renderer/pages/profile/profile-content/showcase/showcase-tabs";
import { useTabStrip } from "@renderer/pages/profile/profile-content/showcase/use-tab-strip";
import "@renderer/pages/profile/profile-content/showcase/showcase-tabs.scss";
import { SHOP_TABS, type ShopTab } from "../catalogue/shop-model";
import "./shop-tabs.scss";

export const tabId = (tab: ShopTab) => `shop-tab-${tab}`;

const TAB_STEPS: Readonly<Record<string, number>> = {
  ArrowLeft: -1,
  ArrowRight: 1,
};

interface ShopTabsProps {
  panelId: string;
  activeTab: ShopTab;
  counts: Readonly<Record<ShopTab, number>>;
  actions: ReactNode;
  onTabChange: (tab: ShopTab) => void;
}

export function ShopTabs({
  panelId,
  activeTab,
  counts,
  actions,
  onTabChange,
}: Readonly<ShopTabsProps>) {
  const { t, i18n } = useTranslation("shop");
  const { formatNumber } = useFormat();
  const { navRef, markCutEdges } = useTabStrip<HTMLDivElement>(
    `${activeTab}:${i18n.language}:${Object.values(counts).join()}`
  );

  const labels: Record<ShopTab, string> = {
    all: t("tab_everything"),
    "game-widget": t("tab_game_widgets"),
    frame: t("tab_frames"),
    "hydra-widget": t("tab_hydra_widgets"),
  };

  const moveTab = (event: KeyboardEvent) => {
    const last = SHOP_TABS.length - 1;
    const current = SHOP_TABS.indexOf(activeTab);
    let next = current + (TAB_STEPS[event.key] ?? 0);
    if (event.key === "Home") next = 0;
    else if (event.key === "End") next = last;
    else if (!(event.key in TAB_STEPS)) return;
    if (next < 0) next = last;
    else if (next > last) next = 0;
    event.preventDefault();
    const tab = SHOP_TABS[next];
    onTabChange(tab);
    document.getElementById(tabId(tab))?.focus({ preventScroll: true });
  };

  return (
    <div className="showcase-tabs shop-tabs">
      <div className="showcase-tabs__bar">
        <div
          ref={navRef}
          className="showcase-tabs__nav"
          onScroll={markCutEdges}
        >
          <div
            className="showcase-tabs__list"
            role="tablist"
            aria-label={t("sections")}
          >
            {SHOP_TABS.map((tab) => {
              const isActive = tab === activeTab;
              return (
                <button
                  key={tab}
                  id={tabId(tab)}
                  role="tab"
                  tabIndex={isActive ? 0 : -1}
                  aria-controls={panelId}
                  type="button"
                  data-track="shop_tab"
                  className={cn("showcase-tabs__tab shop-tabs__tab", {
                    "showcase-tabs__tab--active": isActive,
                  })}
                  aria-selected={isActive}
                  onClick={() => onTabChange(tab)}
                  onKeyDown={moveTab}
                >
                  {labels[tab]}
                  <span className="shop-tabs__count">
                    {formatNumber(counts[tab])}
                  </span>
                  {isActive && (
                    <motion.span
                      className="showcase-tabs__underline"
                      layoutId="shop-tab-underline"
                      layoutDependency={activeTab}
                      transition={INDICATOR_SPRING}
                    />
                  )}
                </button>
              );
            })}
          </div>
        </div>
        <div className="shop-tabs__actions">{actions}</div>
      </div>
    </div>
  );
}
