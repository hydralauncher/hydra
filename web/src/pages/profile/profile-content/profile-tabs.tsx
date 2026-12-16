import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import {
  AppsIcon,
  BookIcon,
  CommentDiscussionIcon,
  ImageIcon,
  RocketIcon,
  StackIcon,
  TrophyIcon,
  type Icon,
} from "@primer/octicons-react";
import { buildProfilePath, KEEP_SCROLL_STATE } from "@shared";
import { isPlainLeftClick } from "../is-plain-left-click";
import "./profile-content.scss";

export type ProfileTabType =
  | "overview"
  | "library"
  | "collections"
  | "reviews"
  | "souvenirs"
  | "screenshots"
  | "missions";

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
  icon: Icon;
}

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
    { id: "overview", label: t("tab_overview"), count: 0, icon: AppsIcon },
    { id: "library", label: t("library"), count: 0, icon: BookIcon },
    {
      id: "collections",
      label: t("tab_collections"),
      count: 0,
      icon: StackIcon,
    },
  ];

  if (showScreenshots) {
    tabs.push({
      id: "screenshots",
      label: t("tab_title", { ns: "screenshots" }),
      count: screenshotsCount,
      icon: ImageIcon,
    });
  }

  tabs.push(
    {
      id: "reviews",
      label: t("user_reviews"),
      count: reviewsTotalCount,
      icon: CommentDiscussionIcon,
    },
    {
      id: "souvenirs",
      label: t("souvenirs"),
      count: souvenirsCount,
      icon: TrophyIcon,
    }
  );

  if (showMissions) {
    tabs.push({
      id: "missions",
      label: t("missions_tab"),
      count: 0,
      icon: RocketIcon,
    });
  }

  return (
    <nav className="profile-tabs" role="tablist">
      {tabs.map((tab) => {
        const isActive = activeTab === tab.id;
        const TabIcon = tab.icon;

        return (
          <Link
            key={tab.id}
            data-track="profile_tab"
            role="tab"
            aria-selected={isActive}
            to={buildProfilePath(userId, tab.id)}
            replace
            state={KEEP_SCROLL_STATE}
            className={`profile-tabs__tab${isActive ? " profile-tabs__tab--on" : ""}`}
            aria-current={isActive ? "page" : undefined}
            onClick={(event) => {
              if (isPlainLeftClick(event)) onTabChange(tab.id);
            }}
          >
            <TabIcon size={16} />
            <span>{tab.label}</span>
            {tab.count > 0 && (
              <span className="profile-tabs__count">{tab.count}</span>
            )}
          </Link>
        );
      })}
    </nav>
  );
}
