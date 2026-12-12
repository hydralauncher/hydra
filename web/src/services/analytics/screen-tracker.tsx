import { useEffect } from "react";
import { useLocation } from "react-router";

import { showScreen } from "./analytics";

/** Tells analytics which screen the router shows. Renders nothing. */
export function ScreenTracker() {
  const { pathname } = useLocation();

  useEffect(() => showScreen(pathname), [pathname]);

  return null;
}
