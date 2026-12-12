import {
  type ReactNode,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { useTranslation } from "react-i18next";
import { Link, NavLink, useLocation } from "react-router";
import { DesktopDownloadIcon, GearIcon, XIcon } from "@primer/octicons-react";
import cn from "classnames";

import type { LibraryGame } from "@types";
import { HYDRA_DESKTOP_DOWNLOAD_URL, removeDiacritics } from "@shared";

import { TextField } from "@renderer/components";
import {
  useAppSelector,
  useGlobalLeaderboardsFeature,
  useLibrary,
} from "@renderer/hooks";
import {
  selectGroupedLibrary,
  selectIsLibraryLoading,
} from "@renderer/features";
import { sortLibraryGames } from "@renderer/helpers";

import { routes } from "./routes";
import { SidebarGameItem } from "./sidebar-game-item";
import { SidebarGameList } from "./sidebar-game-list";
import { SidebarGameListSkeleton } from "./sidebar-game-list-skeleton";
import {
  SIDEBAR_COLLAPSE_MS,
  SIDEBAR_RAIL_QUERY,
  useMediaQuery,
  useSidebarState,
} from "./sidebar-state";

import "./sidebar.scss";

const RECENTLY_PLAYED_LIMIT = 8;
const DESKTOP_CARD_STORAGE_KEY = "sidebar-desktop-card-dismissed";

const playedAt = (game: LibraryGame) =>
  game.lastTimePlayed ? new Date(game.lastTimePlayed).getTime() : 0;

const readDesktopCardDismissed = () => {
  try {
    return localStorage.getItem(DESKTOP_CARD_STORAGE_KEY) === "true";
  } catch {
    return false;
  }
};

/**
 * Shown on the full sidebar. On the rail it folds to no height and fades,
 * so what stays (the icons) slides into place instead of jumping.
 */
function RailCollapse({ children }: Readonly<{ children: ReactNode }>) {
  return (
    <div className="sidebar__collapsible">
      <div className="sidebar__collapsible-inner">{children}</div>
    </div>
  );
}

/**
 * The sections, then the person's library: favorites and recently played,
 * or every match while filtering. It is 240px wide, or a 72px rail when
 * collapsed and on narrow windows, where it can also open over the page.
 * On the rail the favorites stay as icons.
 */
export function Sidebar() {
  const { t } = useTranslation(["sidebar", "app_shell", "library"]);
  const location = useLocation();
  const { isEnabled: isGlobalLeaderboardsEnabled } =
    useGlobalLeaderboardsFeature();
  const { library, updateLibrary } = useLibrary();
  const isLibraryLoading = useAppSelector(selectIsLibraryLoading);
  const groupedLibrary = useAppSelector(selectGroupedLibrary);

  const collapsed = useSidebarState((state) => state.collapsed);
  const overlayOpen = useSidebarState((state) => state.overlayOpen);
  const closeOverlay = useSidebarState((state) => state.closeOverlay);

  const filterRef = useRef<HTMLInputElement>(null);
  const [filterQuery, setFilterQuery] = useState("");
  const [isDesktopCardDismissed, setIsDesktopCardDismissed] = useState(
    readDesktopCardDismissed
  );

  useEffect(() => {
    document.documentElement.dataset.sidebar = collapsed ? "rail" : "full";
  }, [collapsed]);

  const isRail = useMediaQuery(SIDEBAR_RAIL_QUERY);

  // A closing overlay stays over the page while it folds back into the
  // rail, so the page does not shift under it.
  const [isOverlayClosing, setIsOverlayClosing] = useState(false);
  const wasOverlayOpen = useRef(overlayOpen);

  useEffect(() => {
    const wasOpen = wasOverlayOpen.current;
    wasOverlayOpen.current = overlayOpen;
    if (overlayOpen || !wasOpen) {
      setIsOverlayClosing(false);
      return;
    }
    setIsOverlayClosing(true);
    const timer = window.setTimeout(
      () => setIsOverlayClosing(false),
      SIDEBAR_COLLAPSE_MS
    );
    return () => window.clearTimeout(timer);
  }, [overlayOpen]);

  const isOverlay = isRail && (overlayOpen || isOverlayClosing);
  const showsRail = isRail ? !overlayOpen : collapsed;

  // The overlay belongs to narrow windows: navigating or widening the
  // window past the rail breakpoint closes it.
  useEffect(() => {
    closeOverlay();
  }, [location.pathname, isRail, closeOverlay]);

  useEffect(() => {
    if (!overlayOpen) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") closeOverlay();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [overlayOpen, closeOverlay]);

  useEffect(() => {
    void updateLibrary();
  }, [updateLibrary]);

  useEffect(() => {
    const handlePinToggled = () => {
      void updateLibrary();
    };

    window.addEventListener("hydra:game-pin-toggled", handlePinToggled);
    return () =>
      window.removeEventListener("hydra:game-pin-toggled", handlePinToggled);
  }, [updateLibrary]);

  const favorites = useMemo(
    () =>
      sortLibraryGames(
        groupedLibrary.filter((game) => game.favorite),
        "title_asc"
      ),
    [groupedLibrary]
  );

  const recentlyPlayed = useMemo(
    () =>
      groupedLibrary
        .filter((game) => !game.favorite && playedAt(game) > 0)
        .sort((a, b) => playedAt(b) - playedAt(a))
        .slice(0, RECENTLY_PLAYED_LIMIT),
    [groupedLibrary]
  );

  const searchIndex = useMemo(
    () =>
      sortLibraryGames(groupedLibrary, "title_asc").map((game) => ({
        game,
        title: removeDiacritics(game.title ?? "").toLowerCase(),
      })),
    [groupedLibrary]
  );

  // The rail shows the favorites. The filter text stays for when the
  // sidebar opens again.
  const isFiltering = !showsRail && filterQuery.trim().length > 0;

  const filteredGames = useMemo(() => {
    if (!isFiltering) return [];
    const query = removeDiacritics(filterQuery.trim()).toLowerCase();
    return searchIndex
      .filter((entry) => entry.title.includes(query))
      .map((entry) => entry.game);
  }, [isFiltering, filterQuery, searchIndex]);

  const getGameTitle = useCallback((game: LibraryGame) => game.title, []);

  const dismissDesktopCard = () => {
    setIsDesktopCardDismissed(true);
    try {
      localStorage.setItem(DESKTOP_CARD_STORAGE_KEY, "true");
    } catch {
      // Dismissed for this visit only.
    }
  };

  const visibleRoutes = routes.filter(
    (route) => !route.isGlobalLeaderboards || isGlobalLeaderboardsEnabled
  );

  const renderGames = (games: LibraryGame[]) => (
    <ul className="sidebar__menu">
      {games.map((game) => (
        <SidebarGameItem
          key={game.id}
          game={game}
          getGameTitle={getGameTitle}
        />
      ))}
    </ul>
  );

  return (
    <>
      {isOverlay && (
        <div
          className={cn("sidebar-backdrop", {
            "sidebar-backdrop--closing": isOverlayClosing,
          })}
          aria-hidden="true"
          onClick={closeOverlay}
        />
      )}

      <aside
        className={cn("sidebar", {
          "sidebar--overlay": isOverlay,
          "sidebar--overlay-closing": isOverlay && isOverlayClosing,
        })}
        aria-label={t("app_shell:main_navigation")}
      >
        <nav className="sidebar__nav">
          <ul className="sidebar__menu">
            {visibleRoutes.map(({ nameKey, path, render }) => (
              <li key={nameKey} className="sidebar__menu-item">
                <NavLink
                  data-track={`nav_${nameKey}`}
                  to={path}
                  end={path === "/"}
                  className={({ isActive }) =>
                    cn("sidebar__menu-item-button", {
                      "sidebar__menu-item-button--active": isActive,
                    })
                  }
                  title={t(nameKey)}
                >
                  {render()}
                  <span className="sidebar__label">{t(nameKey)}</span>
                </NavLink>
              </li>
            ))}
          </ul>
        </nav>

        <section
          className="sidebar__library"
          aria-label={t("app_shell:your_library")}
        >
          <div className="sidebar__divider" aria-hidden="true" />

          <RailCollapse>
            <div className="sidebar__library-top">
              <div className="sidebar__library-header">
                <h2 className="sidebar__library-title">
                  {t("app_shell:your_library")}
                  {library.length > 0 && (
                    <span className="sidebar__library-count">
                      {" · "}
                      {groupedLibrary.length}
                    </span>
                  )}
                </h2>
                <Link
                  data-track="nav_library"
                  to="/library"
                  className="sidebar__library-open"
                >
                  {t("app_shell:open_library")}
                </Link>
              </div>

              <TextField
                ref={filterRef}
                placeholder={t("filter")}
                aria-label={t("filter")}
                value={filterQuery}
                onChange={(event) => setFilterQuery(event.target.value)}
                theme="dark"
              />
            </div>
          </RailCollapse>

          <div className="sidebar__library-scroll">
            {isLibraryLoading && (
              <RailCollapse>
                <SidebarGameListSkeleton />
              </RailCollapse>
            )}

            {!isLibraryLoading && isFiltering && (
              <SidebarGameList
                games={filteredGames}
                isLoading={false}
                hasActiveFilter
                emptyLabel={t("library:no_results")}
                getGameTitle={getGameTitle}
              />
            )}

            {!isLibraryLoading && !isFiltering && (
              <>
                {favorites.length > 0 && (
                  <section
                    className="sidebar__group"
                    aria-label={t("app_shell:favorites")}
                  >
                    <RailCollapse>
                      <h3 className="sidebar__group-title">
                        {t("app_shell:favorites")}
                      </h3>
                    </RailCollapse>
                    {renderGames(favorites)}
                  </section>
                )}

                {recentlyPlayed.length > 0 && (
                  <RailCollapse>
                    <section
                      className="sidebar__group"
                      aria-label={t("app_shell:recently_played")}
                    >
                      <h3 className="sidebar__group-title">
                        {t("app_shell:recently_played")}
                      </h3>
                      {renderGames(recentlyPlayed)}
                    </section>
                  </RailCollapse>
                )}

                {favorites.length === 0 && recentlyPlayed.length === 0 && (
                  <RailCollapse>
                    <p className="sidebar__library-empty">
                      {groupedLibrary.length > 0 ? (
                        <Link data-track="nav_library" to="/library">
                          {t("app_shell:your_library")}
                        </Link>
                      ) : (
                        t("app_shell:library_empty")
                      )}
                    </p>
                  </RailCollapse>
                )}
              </>
            )}
          </div>
        </section>

        <div className="sidebar__footer">
          {!isDesktopCardDismissed && (
            <RailCollapse>
              <div className="sidebar__desktop-card">
                <button
                  type="button"
                  className="sidebar__desktop-card-dismiss"
                  onClick={dismissDesktopCard}
                  aria-label={t("app_shell:dismiss")}
                  title={t("app_shell:dismiss")}
                >
                  <XIcon size={12} />
                </button>
                <p className="sidebar__desktop-card-title">
                  <DesktopDownloadIcon size={16} />
                  {t("app_shell:desktop_title")}
                </p>
                <p className="sidebar__desktop-card-body">
                  {t("app_shell:desktop_body")}
                </p>
                <a
                  data-track="get_desktop"
                  href={HYDRA_DESKTOP_DOWNLOAD_URL}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="sidebar__desktop-card-link"
                >
                  {t("app_shell:desktop_cta")} →
                </a>
              </div>
            </RailCollapse>
          )}

          <NavLink
            data-track="nav_settings"
            to="/settings"
            className={({ isActive }) =>
              cn("sidebar__menu-item-button", "sidebar__settings", {
                "sidebar__menu-item-button--active": isActive,
              })
            }
            title={t("settings")}
          >
            <GearIcon />
            <span className="sidebar__label">{t("settings")}</span>
          </NavLink>
        </div>
      </aside>
    </>
  );
}
