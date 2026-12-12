import {
  RETROACHIEVEMENTS_CONNECTION_PATH,
  settingsCategoryFromSlug,
} from "@shared";

import { OTHER, type ScreenName } from "./names";

const SCREENS: readonly [RegExp, ScreenName][] = [
  [/^\/$/, "home"],
  [/^\/catalogue$/, "catalogue"],
  [/^\/library(\/collections\/[^/]+)?$/, "library"],
  [/^\/game\/[^/]+\/[^/]+(\/[^/]+)?\/achievements$/, "achievements"],
  [/^\/game\/[^/]+\/[^/]+(\/[^/]+)?$/, "game"],
  [/^\/profile\/[^/]+/, "profile"],
  [/^\/notifications$/, "notifications"],
  [/^\/shop$/, "shop"],
  [/^\/leaderboards(\/|$)/, "leaderboards"],
  [/^\/theme-editor\//, "window.theme_editor"],
];

const SETTINGS_PATH = /^\/settings(?:\/([^/]+))?$/;

/** Splits a page from its tabs: /profile/<id>/reviews is the same view. */
const PROFILE_VIEW = /^\/profile\/[^/]+/;

export interface Screen {
  name: ScreenName;
  /** What is on the screen, to tell two games apart. Never sent or stored. */
  view: string;
}

/** The screen at a path of the router, or null where it only redirects. */
export const screenOf = (path: string): Screen | null => {
  const pathname = path.length > 1 ? path.replace(/\/+$/, "") : path;

  const settings = SETTINGS_PATH.exec(pathname);
  if (settings) {
    const category = settingsCategoryFromSlug(settings[1]);
    return category ? { name: `settings.${category}`, view: "" } : null;
  }

  if (pathname === RETROACHIEVEMENTS_CONNECTION_PATH) {
    return { name: "window.retroachievements", view: "" };
  }

  const match = SCREENS.find(([pattern]) => pattern.test(pathname));
  const name = match ? match[1] : OTHER;

  switch (name) {
    case "game":
    case "achievements":
      return { name, view: pathname };
    case "profile":
      return { name, view: PROFILE_VIEW.exec(pathname)?.[0] ?? "" };
    default:
      return { name, view: "" };
  }
};
