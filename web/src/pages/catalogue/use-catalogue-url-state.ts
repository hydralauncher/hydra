import { useEffect, useLayoutEffect, useMemo, useRef } from "react";
import { useLocation, useNavigate } from "react-router";

import { KEEP_SCROLL_STATE } from "@shared";
import { setSearchState } from "@renderer/features";
import { useAppDispatch, useAppSelector } from "@renderer/hooks";

import {
  buildCatalogueSearch,
  hasCatalogueParams,
  parseCatalogueSearch,
  withoutPage,
  type CatalogueUrlOptions,
} from "./catalogue-url";

/** Typing and slider drags settle before they rewrite the URL. */
const REPLACE_DELAY_MS = 300;

/**
 * Keeps the catalogue search (in Redux, which the page and the header read)
 * and the URL in step, so a search can be shared, bookmarked and reloaded.
 *
 * - Opening or changing the URL (a link, Back, Forward) loads it into Redux.
 *   A bare /catalogue on arrival keeps the current search instead, so coming
 *   back from the sidebar (or from Settings with a source picked) finds it.
 * - Changing the search on the page writes it to the URL: a page turn pushes
 *   an entry so Back returns to the previous page, anything else replaces it.
 */
export function useCatalogueUrlState({
  allowProtonFilters,
}: CatalogueUrlOptions) {
  const location = useLocation();
  const navigate = useNavigate();
  const dispatch = useAppDispatch();

  const { filters, page, mode } = useAppSelector(
    (state) => state.catalogueSearch
  );

  const stateSearch = useMemo(
    () => buildCatalogueSearch({ filters, page, mode }),
    [filters, page, mode]
  );

  const url = useMemo(() => {
    const params = new URLSearchParams(location.search);
    const state = parseCatalogueSearch(params, { allowProtonFilters });

    return {
      state,
      // Canonical form: what the search would write back.
      search: buildCatalogueSearch(state),
      raw: params.toString(),
      hasParams: hasCatalogueParams(params),
    };
  }, [location.search, allowProtonFilters]);

  // What both sides held the last time they were compared. Knowing which
  // side moved decides the direction, so the two never echo each other.
  const synced = useRef<{ url: string; state: string } | null>(null);
  const pendingWrite = useRef<number | undefined>(undefined);

  // A layout effect, so a URL loaded into Redux paints without a frame of
  // the previous search.
  useLayoutEffect(() => {
    const previous = synced.current;
    synced.current = { url: url.search, state: stateSearch };

    const writeUrl = (search: string, push: boolean) => {
      window.clearTimeout(pendingWrite.current);
      navigate(
        { search: search ? `?${search}` : "" },
        // Filter tweaks keep the scroll position; a new page starts at the
        // top (the app scrolls there on any pushed URL).
        push ? undefined : { replace: true, state: KEEP_SCROLL_STATE }
      );
    };

    // On a fresh load this page mounts in the same commit as BrowserRouter,
    // whose history listener is attached in a layout effect that runs after
    // this one. A navigate now would change the address bar without the
    // router noticing, so the first write waits for the commit to finish.
    const writeFirstUrl = (search: string) => {
      window.clearTimeout(pendingWrite.current);
      pendingWrite.current = window.setTimeout(() => writeUrl(search, false));
    };

    const urlWins =
      previous === null ? url.hasParams : url.search !== previous.url;

    if (urlWins) {
      window.clearTimeout(pendingWrite.current);
      if (url.search !== stateSearch) dispatch(setSearchState(url.state));
      // Drop junk such as page=1 or unknown values from the address bar.
      if (url.raw !== url.search) {
        if (previous === null) writeFirstUrl(url.search);
        else writeUrl(url.search, false);
      }
      return;
    }

    if (previous === null) {
      if (stateSearch !== url.search) writeFirstUrl(stateSearch);
      return;
    }

    if (stateSearch === previous.state) return;

    if (stateSearch === url.search) {
      window.clearTimeout(pendingWrite.current);
      return;
    }

    if (withoutPage(stateSearch) === withoutPage(previous.state)) {
      writeUrl(stateSearch, true);
      return;
    }

    window.clearTimeout(pendingWrite.current);
    const scheduledFrom = window.location.search;
    pendingWrite.current = window.setTimeout(() => {
      // Back or a link got there first; that URL wins.
      if (window.location.search !== scheduledFrom) return;
      writeUrl(stateSearch, false);
    }, REPLACE_DELAY_MS);
  }, [url, stateSearch, dispatch, navigate]);

  // Leaving the page drops a pending write: the URL is no longer ours.
  useEffect(() => () => window.clearTimeout(pendingWrite.current), []);
}
