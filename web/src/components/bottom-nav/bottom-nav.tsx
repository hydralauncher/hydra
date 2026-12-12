import { NavLink } from "react-router";
import { useTranslation } from "react-i18next";
import {
  AppsIcon,
  BookIcon,
  HomeIcon,
  PeopleIcon,
  PersonIcon,
} from "@primer/octicons-react";
import cn from "classnames";

import { useUserDetails } from "@renderer/hooks";
import { AuthPage } from "@shared";
import { bridge } from "@renderer/platform";
import { WindowManager } from "@renderer/platform/main/services/window-manager";

import { AccountMenu } from "../app-header/account-menu";
import type { HeaderCounts } from "../app-header/use-header-counts";
import "./bottom-nav.scss";

const SECTIONS = [
  { path: "/", labelKey: "home", icon: <HomeIcon size={20} /> },
  { path: "/catalogue", labelKey: "catalogue", icon: <AppsIcon size={20} /> },
  { path: "/library", labelKey: "library", icon: <BookIcon size={20} /> },
] as const;

const navClassName = ({ isActive }: { isActive: boolean }) =>
  cn("bottom-nav__item", { "bottom-nav__item--active": isActive });

/** The phone layout's tab bar. It replaces the sidebar under 720px. */
export function BottomNav({ counts }: Readonly<{ counts: HeaderCounts }>) {
  const { t } = useTranslation("app_shell");
  const { userDetails } = useUserDetails();

  const toggleFriends = () => {
    if (WindowManager.isPanelOpen("friends")) {
      WindowManager.closeFriendsWindow();
    } else {
      bridge.openFriendsWindow();
    }
  };

  return (
    <nav className="bottom-nav" aria-label={t("main_navigation")}>
      {SECTIONS.map(({ path, labelKey, icon }) => (
        <NavLink
          data-track={`nav_${labelKey}`}
          key={path}
          to={path}
          end={path === "/"}
          className={navClassName}
        >
          <span className="bottom-nav__icon">{icon}</span>
          <span>{t(labelKey)}</span>
        </NavLink>
      ))}

      {userDetails ? (
        <>
          <button
            data-track="friends_toggle"
            type="button"
            className="bottom-nav__item"
            onClick={toggleFriends}
            aria-label={t("friends_button", { count: counts.onlineFriends })}
          >
            <span className="bottom-nav__icon">
              <PeopleIcon size={20} />
              {counts.onlineFriends > 0 && (
                <span className="bottom-nav__badge">
                  {counts.onlineFriends > 99 ? "99+" : counts.onlineFriends}
                </span>
              )}
              {counts.unreadChat > 0 && (
                <span className="bottom-nav__dot" aria-hidden="true" />
              )}
            </span>
            <span aria-hidden="true">{t("friends")}</span>
          </button>

          <AccountMenu counts={counts} variant="tab" />
        </>
      ) : (
        <button
          data-track="sign_in"
          type="button"
          className="bottom-nav__item"
          onClick={() => bridge.openAuthWindow(AuthPage.SignIn)}
        >
          <span className="bottom-nav__icon">
            <PersonIcon size={20} />
          </span>
          <span>{t("sign_in")}</span>
        </button>
      )}
    </nav>
  );
}
