import { useCallback, useSyncExternalStore } from "react";
import { create } from "zustand";

const COLLAPSED_STORAGE_KEY = "sidebar-collapsed";

/** Below this window width the sidebar is a rail whatever the preference. */
export const SIDEBAR_RAIL_QUERY = "(max-width: 1099px)";
/** Below this window width the sidebar gives way to the bottom tab bar. */
export const PHONE_LAYOUT_QUERY = "(max-width: 719px)";

/**
 * How long the sidebar takes to fold into the rail. Keep it equal to
 * `$collapse-duration` in sidebar.scss.
 */
export const SIDEBAR_COLLAPSE_MS = 240;

const readCollapsed = () => {
  try {
    return localStorage.getItem(COLLAPSED_STORAGE_KEY) === "true";
  } catch {
    return false;
  }
};

const initialCollapsed = readCollapsed();

// Set before the first paint, so a sidebar saved as collapsed starts as the
// rail instead of animating closed on load.
document.documentElement.dataset.sidebar = initialCollapsed ? "rail" : "full";

interface SidebarState {
  /** The person's choice on wide windows: full sidebar or icon rail. */
  collapsed: boolean;
  /** On narrow windows the full sidebar opens over the page instead. */
  overlayOpen: boolean;
  toggle: () => void;
  closeOverlay: () => void;
}

export const useSidebarState = create<SidebarState>((set, get) => ({
  collapsed: initialCollapsed,
  overlayOpen: false,
  toggle: () => {
    if (window.matchMedia(SIDEBAR_RAIL_QUERY).matches) {
      set({ overlayOpen: !get().overlayOpen });
      return;
    }

    const collapsed = !get().collapsed;
    try {
      localStorage.setItem(COLLAPSED_STORAGE_KEY, String(collapsed));
    } catch {
      // The choice lasts for this visit only.
    }
    set({ collapsed });
  },
  closeOverlay: () => set({ overlayOpen: false }),
}));

/** Whether a media query matches, kept live as the window resizes. */
export function useMediaQuery(query: string) {
  const subscribe = useCallback(
    (onChange: () => void) => {
      const list = window.matchMedia(query);
      list.addEventListener("change", onChange);
      return () => list.removeEventListener("change", onChange);
    },
    [query]
  );

  return useSyncExternalStore(
    subscribe,
    () => window.matchMedia(query).matches
  );
}
