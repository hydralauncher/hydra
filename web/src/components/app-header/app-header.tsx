import { useEffect, useState } from "react";
import { Link, useLocation } from "react-router";
import { useTranslation } from "react-i18next";
import {
  BellIcon,
  PeopleIcon,
  SearchIcon,
  SidebarCollapseIcon,
  SidebarExpandIcon,
} from "@primer/octicons-react";
import cn from "classnames";

import { useUserDetails } from "@renderer/hooks";
import { AuthPage, HYDRA_DESKTOP_DOWNLOAD_URL } from "@shared";
import { bridge } from "@renderer/platform";
import { WindowManager } from "@renderer/platform/main/services/window-manager";

import { HydraMark } from "../hydra-mark/hydra-mark";
import { TitleBarSearch } from "./title-bar-search";
import {
  SIDEBAR_RAIL_QUERY,
  useMediaQuery,
  useSidebarState,
} from "../sidebar/sidebar-state";
import { AccountMenu } from "./account-menu";
import type { HeaderCounts } from "./use-header-counts";
import "./title-bar-search.scss";
import "./app-header.scss";

export interface AppHeaderProps {
  hasActiveSubscription: boolean;
  counts: HeaderCounts;
}

const formatCount = (count: number) => (count > 99 ? "99+" : String(count));

const isTypingTarget = (target: EventTarget | null) =>
  target instanceof HTMLElement &&
  (target.isContentEditable ||
    ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName));

/**
 * The web app's header. The browser draws the window and its back and
 * forward buttons, so this is a site header: the sidebar toggle and the
 * Hydra mark, search, then friends, notifications and the account menu.
 */
export function AppHeader({
  hasActiveSubscription,
  counts,
}: Readonly<AppHeaderProps>) {
  const { t } = useTranslation(["app_shell", "sidebar"]);
  const { userDetails } = useUserDetails();
  const location = useLocation();

  const collapsed = useSidebarState((state) => state.collapsed);
  const overlayOpen = useSidebarState((state) => state.overlayOpen);
  const toggleSidebar = useSidebarState((state) => state.toggle);

  const [isSearchOpen, setIsSearchOpen] = useState(false);

  // "/" focuses search from anywhere outside a text field.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "/" || event.ctrlKey || event.metaKey || event.altKey) {
        return;
      }
      if (isTypingTarget(event.target)) return;
      if (document.querySelector("[data-hydra-dialog]")) return;

      const input = document.querySelector<HTMLInputElement>(
        ".app-header .title-bar-search__input"
      );
      if (!input) return;

      event.preventDefault();
      setIsSearchOpen(true);
      input.focus();
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  useEffect(() => {
    setIsSearchOpen(false);
  }, [location.pathname]);

  const openPhoneSearch = () => {
    setIsSearchOpen(true);
    requestAnimationFrame(() => {
      document
        .querySelector<HTMLInputElement>(".app-header .title-bar-search__input")
        ?.focus();
    });
  };

  const toggleFriends = () => {
    if (WindowManager.isPanelOpen("friends")) {
      WindowManager.closeFriendsWindow();
    } else {
      bridge.openFriendsWindow();
    }
  };

  // On narrow windows the sidebar is a rail whatever the preference, and
  // the toggle opens it over the page.
  const isRail = useMediaQuery(SIDEBAR_RAIL_QUERY);
  const sidebarExpanded = isRail ? overlayOpen : !collapsed;

  return (
    <header
      className={cn("app-header", { "app-header--searching": isSearchOpen })}
    >
      <div className="app-header__brand">
        <button
          data-track="sidebar_toggle"
          type="button"
          className="app-header__icon-button app-header__sidebar-toggle"
          onClick={toggleSidebar}
          aria-label={t(
            sidebarExpanded ? "collapse_sidebar" : "expand_sidebar"
          )}
          title={t(sidebarExpanded ? "collapse_sidebar" : "expand_sidebar")}
        >
          {sidebarExpanded ? (
            <SidebarCollapseIcon size={16} />
          ) : (
            <SidebarExpandIcon size={16} />
          )}
        </button>

        <Link
          data-track="nav_home"
          to="/"
          className="app-header__home"
          aria-label={t("home_link")}
        >
          <HydraMark cloud={hasActiveSubscription} />
        </Link>
      </div>

      <div
        role="search"
        className="app-header__search"
        onBlur={(event) => {
          if (!event.currentTarget.contains(event.relatedTarget as Node)) {
            setIsSearchOpen(false);
          }
        }}
      >
        <TitleBarSearch />
      </div>

      <div className="app-header__actions">
        <button
          type="button"
          className="app-header__icon-button app-header__phone-search"
          onClick={openPhoneSearch}
          aria-label={t("header:search")}
        >
          <SearchIcon size={18} />
        </button>

        {userDetails ? (
          <>
            <button
              data-track="friends_toggle"
              type="button"
              className="app-header__friends"
              onClick={toggleFriends}
              aria-label={t("friends_button", { count: counts.onlineFriends })}
              title={t("friends_and_chat")}
            >
              <PeopleIcon size={16} />
              {counts.onlineFriends > 0 && (
                <span className="app-header__online-count">
                  {formatCount(counts.onlineFriends)}
                </span>
              )}
              {counts.unreadChat > 0 && (
                <span className="app-header__unread-dot" aria-hidden="true" />
              )}
            </button>

            <Link
              data-track="nav_notifications"
              to="/notifications"
              className="app-header__icon-button app-header__bell"
              aria-label={
                counts.notifications > 0
                  ? t("notifications_unread", { count: counts.notifications })
                  : t("notifications")
              }
              title={t("notifications")}
            >
              <BellIcon size={16} />
              {counts.notifications > 0 && (
                <span className="app-header__bell-count">
                  {formatCount(counts.notifications)}
                </span>
              )}
            </Link>

            <span className="app-header__account">
              <AccountMenu counts={counts} />
            </span>
          </>
        ) : (
          <>
            <a
              data-track="get_desktop"
              href={HYDRA_DESKTOP_DOWNLOAD_URL}
              target="_blank"
              rel="noopener noreferrer"
              className="app-header__text-link"
            >
              {t("get_desktop")}
            </a>
            <button
              data-track="sign_in"
              type="button"
              className="app-header__sign-in"
              onClick={() => bridge.openAuthWindow(AuthPage.SignIn)}
            >
              {t("sign_in")}
            </button>
          </>
        )}
      </div>
    </header>
  );
}
