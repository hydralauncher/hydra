import React from "react";
import ReactDOM from "react-dom/client";
import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import { Provider } from "react-redux";
import LanguageDetector from "i18next-browser-languagedetector";
import { BrowserRouter, Route, Routes } from "react-router";

import "@fontsource/noto-sans/400.css";
import "@fontsource/noto-sans/500.css";
import "@fontsource/noto-sans/700.css";

import "./history-hold";

import "react-loading-skeleton/dist/skeleton.css";
import "react-tooltip/dist/react-tooltip.css";

import { CollectionContextMenuProvider } from "@renderer/context";
import { prefetchOpenedProfile } from "@renderer/context/user-profile/profile-prefetch";
import { GameOptionsModalProvider } from "@renderer/context/game-options-modal/game-options-modal.context";

import { App } from "./app";

import { store } from "./store";

import resources from "@locales";

import { logger } from "./logger";
import { clearStateFromPreviousSession } from "./session-state";
import * as Sentry from "@sentry/react";
import { ErrorBoundary } from "./components/error-boundary/error-boundary";
import { levelDBService } from "./services/leveldb.service";
import Catalogue from "./pages/catalogue/catalogue";
import Home from "./pages/home/home";
import GameDetails from "./pages/game-details/game-details";
import Settings from "./pages/settings/settings";
import Profile from "./pages/profile/profile";
import Achievements from "./pages/achievements/achievements";
import ThemeEditor from "./pages/theme-editor/theme-editor";
import Library from "./pages/library/library";
import Notifications from "./pages/notifications/notifications";
import Shop from "./pages/shop/shop";
import Leaderboards from "./pages/leaderboards/leaderboards";
import RetroAchievementsConnectionWindow from "./pages/retroachievements-connection-window/retroachievements-connection-window";
import NotFound from "./pages/not-found/not-found";
import { RETROACHIEVEMENTS_CONNECTION_PATH, toAppPath } from "@shared";
import type { UserPreferences } from "@types";

import {
  bridge,
  CALLBACK_PATH,
  completeSignIn,
  getCurrentUser,
  startPlatform,
} from "@renderer/platform";
import { env } from "./platform/env";
import {
  reportUncaughtError,
  reportUnhandledRejection,
  ScreenTracker,
  startAnalytics,
} from "./services/analytics";

console.log = logger.log;

// Sentry 11 collects user info (IP), cookies, headers and bodies unless told
// otherwise. These are the v10 defaults (`sendDefaultPii` off), as the
// migration guide spells them out.
const SENTRY_SENSITIVE_KEYS = ["forwarded", "-ip", "remote-", "via", "-user"];

if (env.sentryDsn) {
  Sentry.init({
    dsn: env.sentryDsn,
    integrations: [Sentry.browserTracingIntegration()],
    tracesSampleRate: 0.5,
    release: "hydra-web@" + env.version,
    dataCollection: {
      userInfo: false,
      cookies: false,
      httpHeaders: {
        request: { deny: SENTRY_SENSITIVE_KEYS },
        response: { deny: SENTRY_SENSITIVE_KEYS },
      },
      httpBodies: [],
      urlQueryParams: { deny: SENTRY_SENSITIVE_KEYS },
    },
  });
}

globalThis.addEventListener("unhandledrejection", (event) => {
  reportUnhandledRejection(event.reason);
  logger.uncaught("Unhandled promise rejection", event.reason);
});

globalThis.addEventListener("error", (event) => {
  reportUncaughtError(event);
  logger.uncaught("Uncaught error", event.error ?? event.message);
});

// Hydra Auth sends the browser back here; the router never sees this path.
if (location.pathname === CALLBACK_PATH) {
  const returnTo = await completeSignIn().catch((error) => {
    logger.error("Sign-in failed", error);
    return "/";
  });
  history.replaceState(null, "", returnTo);
}

// Old bookmarks and links use the hash router (`/#/game/...`) or old query
// parameters. Rewrite them before the router reads the URL.
{
  const currentPath = `${location.pathname}${location.search}${location.hash}`;
  const appPath = toAppPath(currentPath);
  if (appPath !== currentPath) history.replaceState(null, "", appPath);
}

// The theme editor opens in its own tab; it needs no socket or library sync.
const isEditorTab = location.pathname.startsWith("/theme-editor/");
const platformStarted = startPlatform({ background: isEditorTab });

await clearStateFromPreviousSession();

const syncDocumentLanguage = (language: string) => {
  document.documentElement.lang = language;
  document.documentElement.dir = i18n.dir(language);
};

await i18n
  .use(LanguageDetector)
  .use(initReactI18next)
  .init({
    resources,
    fallbackLng: "en",
    interpolation: {
      escapeValue: false,
    },
  });

const userPreferences = (await levelDBService.get(
  "userPreferences",
  null,
  "json"
)) as Pick<UserPreferences, "language" | "usageAnalytics"> | null;

const requestedLanguage = new URLSearchParams(location.search).get("lng");
if (userPreferences?.language && !requestedLanguage) {
  await i18n.changeLanguage(userPreferences.language);
}

prefetchOpenedProfile();
await platformStarted;

if (!userPreferences?.language) {
  bridge.updateUserPreferences({ language: i18n.language });
}

syncDocumentLanguage(i18n.language);
i18n.on("languageChanged", syncDocumentLanguage);

startAnalytics({
  optedOut: userPreferences?.usageAnalytics === false,
  getUserId: () => getCurrentUser()?.id,
});

bridge.onUserPreferencesUpdated((preferences) => {
  if (preferences?.language && preferences.language !== i18n.language) {
    i18n.changeLanguage(preferences.language).catch((error) => {
      console.error("Failed to change language", error);
    });
  }
});

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <Provider store={store}>
      <ErrorBoundary>
        <BrowserRouter>
          <ScreenTracker />
          <CollectionContextMenuProvider>
            <GameOptionsModalProvider>
              <Routes>
                <Route element={<App />}>
                  <Route path="/" element={<Home />} />
                  <Route path="/catalogue" element={<Catalogue />} />
                  <Route path="/library" element={<Library />} />
                  <Route
                    path="/library/collections/:collectionId"
                    element={<Library />}
                  />
                  <Route
                    path="/game/:shop/:objectId/:slug?"
                    element={<GameDetails />}
                  />
                  <Route
                    path="/game/:shop/:objectId/:slug?/achievements"
                    element={<Achievements />}
                  />
                  <Route path="/settings/:category?" element={<Settings />} />
                  <Route
                    path="/profile/:userId/:tab?/:itemId?"
                    element={<Profile />}
                  />
                  <Route path="/notifications" element={<Notifications />} />
                  <Route path="/shop" element={<Shop />} />
                  <Route
                    path="/leaderboards/:tab?/:shop?/:objectId?"
                    element={<Leaderboards />}
                  />
                  <Route path="*" element={<NotFound />} />
                </Route>

                <Route
                  path="/theme-editor/:themeId"
                  element={<ThemeEditor />}
                />
                <Route
                  path={RETROACHIEVEMENTS_CONNECTION_PATH}
                  element={<RetroAchievementsConnectionWindow />}
                />
              </Routes>
            </GameOptionsModalProvider>
          </CollectionContextMenuProvider>
        </BrowserRouter>
      </ErrorBoundary>
    </Provider>
  </React.StrictMode>
);
