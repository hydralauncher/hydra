import type { ReactNode } from "react";
import { motion } from "framer-motion";
import {
  AppsIcon,
  BookIcon,
  CommentDiscussionIcon,
  GoalIcon,
  ImageIcon,
  TrophyIcon,
  type Icon,
} from "@primer/octicons-react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { buildProfilePath, KEEP_SCROLL_STATE } from "@shared";
import { isPlainLeftClick } from "../is-plain-left-click";
import "./profile-content.scss";

export type ProfileTabType =
  "overview" | "library" | "reviews" | "souvenirs" | "screenshots" | "missions";

const TAB_ICONS: Record<ProfileTabType, Icon> = {
  overview: AppsIcon,
  library: BookIcon,
  reviews: CommentDiscussionIcon,
  souvenirs: TrophyIcon,
  screenshots: ImageIcon,
  missions: GoalIcon,
};

const getTabPath = (
  userId: string,
  tab: ProfileTabType,
  hasOverview: boolean
) => {
  if (tab === "overview") return buildProfilePath(userId);
  if (tab === "library" && !hasOverview) return buildProfilePath(userId);
  return buildProfilePath(userId, tab);
};

const TAB_INDICATOR_SPRING = {
  type: "spring",
  stiffness: 300,
  damping: 30,
} as const;

interface ProfileTabsProps {
  userId: string;
  activeTab: ProfileTabType;
  reviewsTotalCount: number;
  souvenirsCount: number;
  screenshotsCount: number;
  showScreenshots: boolean;
  showMissions: boolean;
  showOverview?: boolean;
  actions?: ReactNode;
  onTabChange: (tab: ProfileTabType) => void;
}

interface ProfileTabDefinition {
  id: ProfileTabType;
  label: string;
  count: number;
}

/**
 * Links to /profile/:userId/:tab. A tab switch replaces the history entry
 * and keeps the scroll position, like the old in-page tabs did.
 */
export function ProfileTabs({
  userId,
  activeTab,
  reviewsTotalCount,
  souvenirsCount,
  screenshotsCount,
  showScreenshots,
  showMissions,
  showOverview = false,
  actions,
  onTabChange,
}: Readonly<ProfileTabsProps>) {
  const { t } = useTranslation(["user_profile", "screenshots"]);

  const tabs: ProfileTabDefinition[] = [];

  if (showOverview) {
    tabs.push({ id: "overview", label: t("overview"), count: 0 });
  }

  tabs.push(
    { id: "library", label: t("library"), count: 0 },
    { id: "reviews", label: t("user_reviews"), count: reviewsTotalCount },
    { id: "souvenirs", label: t("souvenirs"), count: souvenirsCount }
  );

  if (showScreenshots) {
    tabs.push({
      id: "screenshots",
      label: t("tab_title", { ns: "screenshots" }),
      count: screenshotsCount,
    });
  }

  if (showMissions) {
    tabs.push({ id: "missions", label: t("missions_tab"), count: 0 });
  }

  const nav = (
    <nav
      className={`profile-content__tabs ${showOverview ? "profile-content__tabs--with-icons" : ""}`}
    >
      {tabs.map((tab) => {
        const isActive = activeTab === tab.id;
        const TabIcon = TAB_ICONS[tab.id];

        return (
          <div key={tab.id} className="profile-content__tab-wrapper">
            <Link
              data-track="profile_tab"
              to={getTabPath(userId, tab.id, showOverview)}
              replace
              state={KEEP_SCROLL_STATE}
              className={`profile-content__tab ${isActive ? "profile-content__tab--active" : ""}`}
              aria-current={isActive ? "page" : undefined}
              // The URL drives the tab. This also switches it when the URL
              // already matches (the tab was changed without one).
              onClick={(event) => {
                if (isPlainLeftClick(event)) onTabChange(tab.id);
              }}
            >
              {showOverview && <TabIcon size={14} />}
              {tab.label}
              {!showOverview && tab.count > 0 && (
                <span className="profile-content__tab-badge">{tab.count}</span>
              )}
            </Link>
            {isActive && (
              <motion.div
                className="profile-content__tab-underline"
                layoutId="tab-underline"
                transition={TAB_INDICATOR_SPRING}
              />
            )}
          </div>
        );
      })}
    </nav>
  );

  if (!actions) return nav;

  return (
    <div className="profile-content__tab-row">
      {nav}
      <div className="profile-content__tab-actions">{actions}</div>
    </div>
  );
}
