import assert from "node:assert/strict";
import fs from "node:fs";
import { createRequire } from "node:module";
import { describe, it } from "node:test";
import * as React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import ts from "typescript";

const LOGS_CATEGORY_ID = "logs";
const LOGS_PANEL = "./logs/settings-context-logs";
const GENERAL_PANEL = "./settings-context-general";
const WINE_MANAGER_PATH = "/wine-manager";

const requireModule = createRequire(import.meta.url);

const transpile = (filename: string) =>
  ts.transpileModule(fs.readFileSync(filename, "utf8"), {
    compilerOptions: {
      module: ts.ModuleKind.CommonJS,
      jsx: ts.JsxEmit.ReactJSX,
      esModuleInterop: true,
    },
    fileName: filename,
  }).outputText;

const settingsSource = transpile(
  "src/renderer/src/pages/settings/settings.tsx"
);
const linuxOnlyRouteSource = transpile(
  "src/renderer/src/components/linux-only-route/linux-only-route.tsx"
);
const routesSource = transpile(
  "src/renderer/src/components/sidebar/routes.tsx"
);

/** Any named export becomes a component that marks where it rendered. */
const componentModule = (marker: string) =>
  new Proxy(
    {},
    {
      get: (_target, exportName) =>
        function Stub() {
          return React.createElement("div", {
            "data-stub": `${marker}#${String(exportName)}`,
          });
        },
    }
  );

const setPlatform = (platform: NodeJS.Platform) => {
  Object.assign(globalThis, { window: { electron: { platform } } });
};

const renderSettings = (
  platform: NodeJS.Platform,
  currentCategoryId: string
) => {
  setPlatform(platform);
  const stubs: Record<string, unknown> = {
    "react-i18next": { useTranslation: () => ({ t: (key: string) => key }) },
    "@renderer/context": {
      SettingsContextProvider: ({ children }: { children: React.ReactNode }) =>
        children,
      SettingsContextConsumer: ({
        children,
      }: {
        children: (value: unknown) => React.ReactNode;
      }) =>
        children({
          currentCategoryId,
          setCurrentCategoryId: () => {},
          appearance: {},
        }),
    },
    "@renderer/hooks": {
      useUserDetails: () => ({ userDetails: null }),
      useFeature: () => ({
        isFeatureEnabled: () => false,
        Feature: { Screenshots: "screenshots" },
      }),
    },
    "./settings.scss": {},
    "@primer/octicons-react": componentModule("icon"),
    "lucide-react": componentModule("icon"),
  };
  const exports: { default?: React.ComponentType } = {};
  new Function("exports", "require", settingsSource)(
    exports,
    (name: string) =>
      stubs[name] ??
      (name.startsWith(".") ? componentModule(name) : requireModule(name))
  );
  return renderToStaticMarkup(React.createElement(exports.default!));
};

const loadRoutes = () => {
  const exports: {
    routes?: { path: string; linuxOnly?: boolean }[];
  } = {};
  new Function("exports", "require", routesSource)(exports, (name: string) =>
    name.startsWith(".") ||
    name === "lucide-react" ||
    name === "@primer/octicons-react"
      ? componentModule(name)
      : requireModule(name)
  );
  return exports.routes!;
};

const renderWineManagerRoute = (platform: NodeJS.Platform) => {
  setPlatform(platform);
  const exports: {
    LinuxOnlyRoute?: (props: { children: React.ReactNode }) => unknown;
  } = {};
  new Function("exports", "require", linuxOnlyRouteSource)(
    exports,
    requireModule
  );
  const { MemoryRouter, Route, Routes } = requireModule("react-router-dom");
  const page = React.createElement("div", { "data-page": "wine-manager" });
  return renderToStaticMarkup(
    React.createElement(
      MemoryRouter,
      { initialEntries: [WINE_MANAGER_PATH] },
      React.createElement(
        Routes,
        null,
        React.createElement(Route, {
          path: WINE_MANAGER_PATH,
          element: React.createElement(
            exports.LinuxOnlyRoute as React.FC<{ children: React.ReactNode }>,
            null,
            page
          ),
        }),
        React.createElement(Route, {
          path: "/",
          element: React.createElement("div", { "data-page": "home" }),
        })
      )
    )
  );
};

describe("Linux-only settings and navigation", () => {
  it("shows the Logs category and panel on Linux", () => {
    const html = renderSettings("linux", LOGS_CATEGORY_ID);

    assert.match(html, />logs</);
    assert.match(html, new RegExp(`data-stub="${LOGS_PANEL}#`));
  });

  for (const platform of ["win32", "darwin"] as const) {
    it(`hides the Logs category on ${platform} and never renders its panel`, () => {
      // Even a stale "logs" selection (e.g. restored state) must not open it.
      const html = renderSettings(platform, LOGS_CATEGORY_ID);

      assert.doesNotMatch(html, />logs</);
      assert.doesNotMatch(html, new RegExp(`data-stub="${LOGS_PANEL}#`));
      assert.match(html, new RegExp(`data-stub="${GENERAL_PANEL}#`));
    });
  }

  it("marks only the Wine manager sidebar route as Linux only", () => {
    const linuxOnly = loadRoutes()
      .filter((route) => route.linuxOnly)
      .map((route) => route.path);

    assert.deepEqual(linuxOnly, [WINE_MANAGER_PATH]);
  });

  it("opens the Wine manager page on Linux", () => {
    assert.match(renderWineManagerRoute("linux"), /data-page="wine-manager"/);
  });

  for (const platform of ["win32", "darwin"] as const) {
    it(`never renders the Wine manager page on ${platform}`, () => {
      assert.doesNotMatch(
        renderWineManagerRoute(platform),
        /data-page="wine-manager"/
      );
    });
  }
});
