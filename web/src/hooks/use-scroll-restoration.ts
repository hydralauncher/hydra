import { useEffect, useRef } from "react";
import { useLocation, useNavigationType } from "react-router";

import { shouldKeepScroll } from "@shared";

/** How long Back waits for a page to grow tall enough to scroll back. */
const RESTORE_TIMEOUT_MS = 1500;

/**
 * The document scrolls, so the app manages its position like a website:
 * a new page starts at the top, and Back or Forward return to where the
 * page was left once its content has loaded far enough to reach it.
 */
export function useScrollRestoration() {
  const location = useLocation();
  const navigationType = useNavigationType();
  const positions = useRef(new Map<string, number>());
  const previousPath = useRef<string | null>(null);

  useEffect(() => {
    if ("scrollRestoration" in window.history) {
      window.history.scrollRestoration = "manual";
    }
  }, []);

  // Remembers where each history entry was scrolled to.
  useEffect(() => {
    const key = location.key;
    const save = () => positions.current.set(key, window.scrollY);
    window.addEventListener("scroll", save, { passive: true });
    return () => window.removeEventListener("scroll", save);
  }, [location.key]);

  useEffect(() => {
    const path = location.pathname + location.search;
    const pathChanged = previousPath.current !== path;
    previousPath.current = path;

    const saved = positions.current.get(location.key);

    // Back to an entry that was never scrolled starts at the top rather
    // than keeping the offset of the page that was just left.
    if (navigationType === "POP" && saved === undefined) {
      window.scrollTo({ top: 0, left: 0, behavior: "instant" });
      return undefined;
    }

    if (navigationType === "POP" && saved !== undefined) {
      const started = performance.now();
      let frame = 0;

      const restore = () => {
        const reachable =
          document.documentElement.scrollHeight - window.innerHeight >= saved;
        window.scrollTo({ top: saved, left: 0, behavior: "instant" });
        if (!reachable && performance.now() - started < RESTORE_TIMEOUT_MS) {
          frame = requestAnimationFrame(restore);
        }
      };

      frame = requestAnimationFrame(restore);
      return () => cancelAnimationFrame(frame);
    }

    // A navigation that keeps the URL (new state only) keeps the position.
    if (pathChanged && !shouldKeepScroll(location.state)) {
      window.scrollTo({ top: 0, left: 0, behavior: "instant" });
    }
    // Record the entry now: one that is never scrolled still has a place
    // to come back to.
    positions.current.set(location.key, window.scrollY);
    return undefined;
    // location.state only matters for the navigation that changed the path.
  }, [location.key, location.pathname, location.search]);
}
