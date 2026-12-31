import { useState } from "react";
import type { ComponentType, ReactNode } from "react";
import { motion } from "framer-motion";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import cn from "classnames";
import {
  AppsIcon,
  BookIcon,
  CommentDiscussionIcon,
  ImageIcon,
} from "@primer/octicons-react";
import { useReducedMotion } from "@renderer/hooks/use-reduced-motion";
import { useStuck } from "@renderer/pages/game-details/hero/use-stuck";
import {
  buildProfilePath,
  KEEP_SCROLL_STATE,
  type ProfilePathTab,
} from "@shared";
import { isPlainLeftClick } from "../../is-plain-left-click";
import type { ProfileTabType } from "../profile-tabs";
import { MissionsIcon } from "./missions-icon";
import { useRewardDot } from "./use-reward-dot";
import { useTabStrip } from "./use-tab-strip";
import "./showcase-tabs.scss";

export const INDICATOR_SPRING = {
  type: "spring",
  stiffness: 300,
  damping: 30,
} as const;

interface ShowcaseTab {
  id: ProfileTabType;
  path: ProfilePathTab | null;
  label: string;
  icon: ComponentType<{ size?: number }>;
  isActive: boolean;
}

interface ShowcaseTabsProps {
  userId: string;
  activeTab: ProfileTabType;
  showScreenshots: boolean;
  showMissions: boolean;
  /** Keeps the tabs under the app header while the page scrolls. */
  isSticky: boolean;
  actions: ReactNode;
  onTabChange: (tab: ProfileTabType) => void;
}

export function ShowcaseTabs({
  userId,
  activeTab,
  showScreenshots,
  showMissions,
  isSticky,
  actions,
  onTabChange,
}: Readonly<ShowcaseTabsProps>) {
  const { t, i18n } = useTranslation(["user_profile", "screenshots"]);
  const isMotionReduced = useReducedMotion();
  const hasReward = useRewardDot(showMissions, activeTab !== "missions");
  const [barElement, setBarElement] = useState<HTMLDivElement | null>(null);
  const isStuck = useStuck(isSticky ? barElement : null) && isSticky;
  const capturesTab = showScreenshots ? "screenshots" : "souvenirs";

  const tabs: ShowcaseTab[] = [
    {
      id: "overview",
      path: null,
      label: t("overview"),
      icon: AppsIcon,
      isActive: activeTab === "overview",
    },
    {
      id: "library",
      path: "library",
      label: t("library"),
      icon: BookIcon,
      isActive: activeTab === "library",
    },
    {
      id: capturesTab,
      path: capturesTab,
      label: t("tab_title", { ns: "screenshots" }),
      icon: ImageIcon,
      isActive: activeTab === "screenshots" || activeTab === "souvenirs",
    },
    {
      id: "reviews",
      path: "reviews",
      label: t("user_reviews"),
      icon: CommentDiscussionIcon,
      isActive: activeTab === "reviews",
    },
  ];

  if (showMissions) {
    tabs.push({
      id: "missions",
      path: "missions",
      label: t("missions_tab"),
      icon: MissionsIcon,
      isActive: activeTab === "missions",
    });
  }

  const { navRef, markCutEdges } = useTabStrip(
    `${activeTab}:${hasReward}:${i18n.language}:${showMissions}`
  );

  // Picking a tab from the stuck bar starts that tab at its top. The content
  // under the bar tells where the bar sits when it isn't stuck.
  const scrollToTabStart = () => {
    const content = barElement?.nextElementSibling;
    if (!isStuck || !barElement || !content) return;
    const stuckBottom = barElement.getBoundingClientRect().bottom;
    window.scrollBy({
      top: content.getBoundingClientRect().top - stuckBottom,
      behavior: "instant",
    });
  };

  const nav = (
    <nav ref={navRef} className="showcase-tabs__nav" onScroll={markCutEdges}>
      <div className="showcase-tabs__list">
        {tabs.map((tab) => {
          const TabIcon = tab.icon;
          const isRewardWaiting = tab.id === "missions" && hasReward;

          return (
            <Link
              key={tab.path ?? tab.id}
              data-track="profile_tab"
              to={buildProfilePath(userId, tab.path)}
              replace
              state={KEEP_SCROLL_STATE}
              className={cn("showcase-tabs__tab", {
                "showcase-tabs__tab--active": tab.isActive,
              })}
              aria-current={tab.isActive ? "page" : undefined}
              onClick={(event) => {
                if (!isPlainLeftClick(event)) return;
                scrollToTabStart();
                onTabChange(tab.id);
              }}
            >
              <TabIcon size={16} />
              {tab.label}
              {isRewardWaiting && (
                <span
                  className="showcase-tabs__dot"
                  role="img"
                  title={t("rewards_ready")}
                  aria-label={t("rewards_ready")}
                />
              )}
              {tab.isActive && (
                <motion.span
                  className="showcase-tabs__underline"
                  layoutId={
                    isMotionReduced ? undefined : "showcase-tab-underline"
                  }
                  layoutDependency={activeTab}
                  transition={INDICATOR_SPRING}
                />
              )}
            </Link>
          );
        })}
      </div>
    </nav>
  );

  return (
    <div
      ref={setBarElement}
      className={cn("showcase-tabs", {
        "showcase-tabs--sticky": isSticky,
        "showcase-tabs--stuck": isStuck,
      })}
    >
      <div className="showcase-tabs__bar">
        {nav}
        {actions}
      </div>
    </div>
  );
}
