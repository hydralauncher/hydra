import { motion } from "framer-motion";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { buildProfilePath, KEEP_SCROLL_STATE } from "@shared";
import { isPlainLeftClick } from "../is-plain-left-click";
import "./profile-content.scss";

export type ProfileTabType =
  "library" | "reviews" | "souvenirs" | "screenshots" | "missions";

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
  onTabChange,
}: Readonly<ProfileTabsProps>) {
  const { t } = useTranslation(["user_profile", "screenshots"]);

  const tabs: ProfileTabDefinition[] = [
    { id: "library", label: t("library"), count: 0 },
    { id: "reviews", label: t("user_reviews"), count: reviewsTotalCount },
    { id: "souvenirs", label: t("souvenirs"), count: souvenirsCount },
  ];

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

  return (
    <nav className="profile-content__tabs">
      {tabs.map((tab) => {
        const isActive = activeTab === tab.id;

        return (
          <div key={tab.id} className="profile-content__tab-wrapper">
            <Link
              data-track="profile_tab"
              to={buildProfilePath(userId, tab.id)}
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
              {tab.label}
              {tab.count > 0 && (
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
}
