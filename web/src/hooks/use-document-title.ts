import { useEffect } from "react";

import { documentTitle } from "@renderer/helpers/document-title";

/**
 * Names the browser tab after the page: "Library · Hydra". Pass null while
 * the page's name is still loading; the tab then shows "Hydra".
 */
export function useDocumentTitle(title: string | null | undefined) {
  useEffect(() => {
    documentTitle.setPage(title ?? null);
  }, [title]);

  useEffect(() => () => documentTitle.setPage(null), []);
}
