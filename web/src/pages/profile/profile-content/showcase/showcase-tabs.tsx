import { Fragment, useCallback, useLayoutEffect, useRef } from "react";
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
import {
  PHONE_LAYOUT_QUERY,
  useMediaQuery,
} from "@renderer/components/sidebar/sidebar-state";
import { useReducedMotion } from "@renderer/hooks/use-reduced-motion";
import {
  buildProfilePath,
  KEEP_SCROLL_STATE,
  type ProfilePathTab,
} from "@shared";
import { isPlainLeftClick } from "../../is-plain-left-click";
import type { ProfileTabType } from "../profile-tabs";
import { MissionsIcon } from "./missions-icon";
import { useRewardDot } from "./use-reward-dot";
import "./showcase-tabs.scss";

const ACTIVE_TAB_MARGIN_PX = 24;
const INDICATOR_SPRING = {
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
  actions: ReactNode;
  onTabChange: (tab: ProfileTabType) => void;
}

export function ShowcaseTabs({
  userId,
  activeTab,
  showScreenshots,
  showMissions,
  actions,
  onTabChange,
}: Readonly<ShowcaseTabsProps>) {
  const { t, i18n } = useTranslation(["user_profile", "screenshots"]);
  const isMotionReduced = useReducedMotion();
  const isPhone = useMediaQuery(PHONE_LAYOUT_QUERY);
  const hasReward = useRewardDot(showMissions, activeTab !== "missions");
  const navRef = useRef<HTMLElement>(null);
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

  const markCutEdges = useCallback(() => {
    const nav = navRef.current;
    if (!nav) return;
    const end = nav.scrollWidth - nav.clientWidth;
    nav.toggleAttribute("data-cut-start", nav.scrollLeft > 1);
    nav.toggleAttribute("data-cut-end", nav.scrollLeft < end - 1);
  }, []);

  const revealActiveTab = useCallback(() => {
    const nav = navRef.current;
    const tab = nav?.querySelector<HTMLElement>("[aria-current]");
    if (!nav || !tab) return;
    const navBox = nav.getBoundingClientRect();
    const tabBox = tab.getBoundingClientRect();
    const before = tabBox.left - navBox.left - ACTIVE_TAB_MARGIN_PX;
    const after = tabBox.right - navBox.right + ACTIVE_TAB_MARGIN_PX;
    if (before < 0) nav.scrollLeft += before;
    else if (after > 0) nav.scrollLeft += after;
  }, []);

  useLayoutEffect(() => {
    const nav = navRef.current;
    if (!nav) return undefined;
    const observer = new ResizeObserver(() => {
      revealActiveTab();
      markCutEdges();
    });
    observer.observe(nav);
    return () => observer.disconnect();
  }, [markCutEdges, revealActiveTab]);

  useLayoutEffect(() => {
    revealActiveTab();
    markCutEdges();
  }, [
    activeTab,
    hasReward,
    i18n.language,
    markCutEdges,
    revealActiveTab,
    showMissions,
  ]);

  const nav = (
    <nav
      key="tabs"
      ref={navRef}
      className="showcase-tabs__nav"
      onScroll={markCutEdges}
    >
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
                if (isPlainLeftClick(event)) onTabChange(tab.id);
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
  const actionsGroup = <Fragment key="actions">{actions}</Fragment>;

  return (
    <div className="showcase-tabs">
      {isPhone ? [actionsGroup, nav] : [nav, actionsGroup]}
    </div>
  );
}
