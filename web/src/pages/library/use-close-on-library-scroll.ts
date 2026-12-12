import { useEffect, useState } from "react";

// Wheeling inside a menu (or a context menu opened from it) scrolls that
// menu, not the page.
const MENU_SURFACES = ".library-toolbar-menu__content, .context-menu";

/**
 * A toolbar menu closes once the user scrolls the page: the toolbar slides
 * away under the header and would leave it floating. Programmatic scrolls
 * only ever go up (a filter change bringing the list back to its first row),
 * and those keep the menu open for the next pick.
 */
export function useCloseOnLibraryScroll() {
  const [open, setOpen] = useState(false);

  useEffect(() => {
    if (!open) return;

    const openedAtY = window.scrollY;

    const closeOnUserScroll = (event: Event) => {
      if (
        event.target instanceof Element &&
        event.target.closest(MENU_SURFACES)
      ) {
        return;
      }
      setOpen(false);
    };

    // Keyboard and scrollbar scrolling send no wheel or touch events.
    const closeOnScrollDown = () => {
      if (window.scrollY > openedAtY) setOpen(false);
    };

    window.addEventListener("wheel", closeOnUserScroll, { passive: true });
    window.addEventListener("touchmove", closeOnUserScroll, { passive: true });
    window.addEventListener("scroll", closeOnScrollDown, { passive: true });

    return () => {
      window.removeEventListener("wheel", closeOnUserScroll);
      window.removeEventListener("touchmove", closeOnUserScroll);
      window.removeEventListener("scroll", closeOnScrollDown);
    };
  }, [open]);

  return [open, setOpen] as const;
}
