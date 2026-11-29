import { useEffect } from "react";
import { useLocation } from "react-router-dom";

import { trackPageview } from "../../services/analytics";

// Sends a pageview whenever the HashRouter changes route. A pageview counts
// once the window has focus: starting in Big Picture loads the main window
// hidden, and it stays unfocused until Big Picture closes.
export function AnalyticsPageviews() {
  const { pathname } = useLocation();

  useEffect(() => {
    if (document.hasFocus()) {
      trackPageview(pathname);
      return;
    }

    const onFocus = () => trackPageview(pathname);
    globalThis.addEventListener("focus", onFocus, { once: true });
    return () => globalThis.removeEventListener("focus", onFocus);
  }, [pathname]);

  return null;
}
