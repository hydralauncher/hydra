import { useEffect } from "react";
import { useLocation } from "react-router-dom";

import { trackPageview } from "../../services/analytics";

// Sends a pageview whenever the HashRouter changes route.
export function AnalyticsPageviews() {
  const { pathname } = useLocation();

  useEffect(() => {
    trackPageview(pathname);
  }, [pathname]);

  return null;
}
