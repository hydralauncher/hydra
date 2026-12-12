const HELP_CENTER_URL = "https://help.hydralauncher.gg/knowledge/article";

// Article ids per help-center language, keyed by the `data-open-article` value.
const ARTICLES: Record<string, Record<string, number>> = {
  pt: {
    "cannot-write-directory": 1429,
    seeding: 1442,
    "peers-and-seeds": 1449,
    "steam-achievements": 1412,
    "install-duckstation": 6441,
    "install-pcsx2": 6192,
    "install-rpcs3": 6510,
    "install-retroarch": 7108,
    "install-ppsspp": 7315,
    "install-dolphin": 7268,
    "install-shadps4": 7859,
    "wii-saves": 7384,
    "retroachievements-emulators": 6629,
    "downloading-metadata": 7719,
  },
  en: {
    "cannot-write-directory": 4122,
    seeding: 4116,
    "peers-and-seeds": 4119,
    "steam-achievements": 4140,
    "install-duckstation": 6465,
    "install-pcsx2": 6390,
    "install-rpcs3": 6524,
    "install-retroarch": 7120,
    "install-ppsspp": 7328,
    "install-dolphin": 7281,
    "install-shadps4": 7871,
    "wii-saves": 7406,
    "retroachievements-emulators": 6692,
    "downloading-metadata": 7773,
  },
  ru: {
    "install-duckstation": 6479,
    "install-pcsx2": 6429,
    "install-rpcs3": 6541,
    "install-retroarch": 7135,
    "install-ppsspp": 7338,
    "install-dolphin": 7292,
    "install-shadps4": 7880,
    "wii-saves": 7422,
    "retroachievements-emulators": 6717,
    "downloading-metadata": 7848,
  },
  es: {
    "install-duckstation": 6492,
    "install-pcsx2": 6410,
    "install-rpcs3": 6552,
    "install-retroarch": 7142,
    "install-ppsspp": 7375,
    "install-dolphin": 7303,
    "install-shadps4": 7893,
    "wii-saves": 7431,
    "retroachievements-emulators": 6743,
    "downloading-metadata": 7854,
  },
};

/** Opens a guide article on the help center (the desktop app replaced the in-app widget). */
export const openHelpArticle = (article: string, language: string) => {
  const articleId =
    ARTICLES[language.slice(0, 2)]?.[article] ?? ARTICLES.en[article];
  if (!articleId) return;
  window.open(
    `${HELP_CENTER_URL}/${articleId}`,
    "_blank",
    "noopener,noreferrer"
  );
};
