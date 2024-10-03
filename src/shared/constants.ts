export enum Downloader {
  RealDebrid,
  Torrent,
  Gofile,
  PixelDrain,
  Qiwi,
}

export enum DownloadSourceStatus {
  UpToDate,
  Errored,
}

export enum CatalogueCategory {
  Hot = "hot",
  Weekly = "weekly",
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
  goldberg2 = "Goldberg2",
  userstats = "user_stats",
  rld = "RLD!",
}
