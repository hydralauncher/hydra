export enum CatalogueCategory {
  Hot = "hot",
  Weekly = "weekly",
  Achievements = "achievements",
}

export enum SteamContentDescriptor {
  SomeNudityOrSexualContent = 1,
  FrequenceViolenceOrGore = 2,
  AdultOnlySexualContent = 3,
  FrequentNudityOrSexualContent = 4,
  GeneralMatureContent = 5,
}

export enum AchievementSource {
  codex = "CODEX",
  rune = "RUNE",
  onlineFix = "OnlineFix",
  goldberg = "Goldberg",
  userstats = "user_stats",
  Steam = "Steam",
  rld = "RLD!",
  empress = "EMPRESS",
  skidrow = "SKIDROW",
  creamAPI = "CreamAPI",
  smartSteamEmu = "SmartSteamEmu",
  _3dm = "3dm",
  flt = "FLT",
  rle = "RLE",
  razor1911 = "RAZOR1911",
  ali213 = "ALI213",
}

export enum AuthPage {
  SignIn = "/",
  UpdateEmail = "/update-email",
  UpdatePassword = "/update-password",
  TwoFactor = "/two-factor",
  TwoFactorSetup = "/two-factor/setup",
}

export const WINDOWS_GAME_EXECUTABLE_EXTENSIONS = ["exe", "lnk", "bat", "cmd"];

export const LINUX_GAME_EXECUTABLE_EXTENSIONS = [
  ...WINDOWS_GAME_EXECUTABLE_EXTENSIONS,
  "AppImage",
  "sh",
  "x86_64",
  "x86",
  "run",
  "bin",
];

export const DARWIN_GAME_EXECUTABLE_EXTENSIONS = ["app"];

export const getGameExecutableFilters = (
  platform: string,
  labels: { executable: string; allFiles: string }
) => {
  if (platform === "linux") {
    return [
      { name: labels.executable, extensions: LINUX_GAME_EXECUTABLE_EXTENSIONS },
      { name: labels.allFiles, extensions: ["*"] },
    ];
  }

  if (platform === "darwin") {
    return [
      {
        name: labels.executable,
        extensions: DARWIN_GAME_EXECUTABLE_EXTENSIONS,
      },
    ];
  }

  return [
    { name: labels.executable, extensions: WINDOWS_GAME_EXECUTABLE_EXTENSIONS },
  ];
};

export const GAMEMODE_SITE_URL = "https://github.com/FeralInteractive/gamemode";
export const MANGOHUD_SITE_URL = "https://github.com/flightlessmango/MangoHud";

export const CLOUD_GIFT_RECEIVED_NOTIFICATION = "CLOUD_GIFT_RECEIVED";
export const CLOUD_GIFT_STATUS_PENDING_ACCEPTANCE = "PENDING_ACCEPTANCE";
export const CLOUD_GIFT_ID_VARIABLE = "giftId";

export const NOTIFICATIONS_FETCH_FILTER = "all";
export const NOTIFICATIONS_FETCH_TAKE = 20;
export const NOTIFICATIONS_FETCH_SKIP = 0;

// The API reports a friend's current game for Steam and Epic only unless asked,
// so a friend in a Classics (LaunchBox) game would show as merely online.
export const PROFILE_FRIENDS_PATH =
  "/profile/friends?shop=steam&shop=launchbox";

/** Hydra's public site: the desktop download and the legal pages. */
export const HYDRA_SITE_URL = "https://hydralauncher.gg";
export const HYDRA_DESKTOP_DOWNLOAD_URL = `${HYDRA_SITE_URL}/#download`;
export const HYDRA_HELP_CENTER_URL = `${HYDRA_SITE_URL}/help`;
export const HYDRA_TERMS_URL = `${HYDRA_SITE_URL}/legal/terms-of-use`;
export const HYDRA_PRIVACY_URL = `${HYDRA_SITE_URL}/legal/privacy-policy`;
