import React from "react";
import ReactDOM from "react-dom/client";
import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import { Provider } from "react-redux";
import { BrowserRouter, Route, Routes } from "react-router";

import "@fontsource/noto-sans/400.css";
import "@fontsource/noto-sans/500.css";
import "@fontsource/noto-sans/700.css";

import "react-loading-skeleton/dist/skeleton.css";
import "react-tooltip/dist/react-tooltip.css";

import { CollectionContextMenuProvider } from "@renderer/context";
import { GameOptionsModalProvider } from "@renderer/context/game-options-modal/game-options-modal.context";
import { ErrorBoundary } from "@renderer/components/error-boundary/error-boundary";
import Profile from "@renderer/pages/profile/profile";
import { startPlatform } from "@renderer/platform";
import resources from "@locales";

import { store } from "../store";
import { EmbedApp, HostNavigation } from "./embed-app";
import { hostLanguage } from "./host";

await startPlatform({ background: true });

await i18n.use(initReactI18next).init({
  resources,
  lng: hostLanguage(),
  fallbackLng: "en",
  interpolation: {
    escapeValue: false,
  },
});

document.documentElement.lang = i18n.language;
document.documentElement.dir = i18n.dir(i18n.language);

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <Provider store={store}>
      <ErrorBoundary>
        <BrowserRouter>
          <CollectionContextMenuProvider>
            <GameOptionsModalProvider>
              <Routes>
                <Route element={<EmbedApp />}>
                  <Route
                    path="/profile/:userId/:tab?/:itemId?"
                    element={<Profile />}
                  />
                  <Route path="*" element={<HostNavigation />} />
                </Route>
              </Routes>
            </GameOptionsModalProvider>
          </CollectionContextMenuProvider>
        </BrowserRouter>
      </ErrorBoundary>
    </Provider>
  </React.StrictMode>
);
