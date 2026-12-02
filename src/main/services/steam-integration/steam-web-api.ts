import { WireType } from "@bufbuild/protobuf/wire";
import {
  achievementsMessage,
  familyGroupMessage,
  familyPlaytimeMessage,
  lastPlayedMessage,
  ownedGamesMessage,
  readSteamMessage,
  sharedLibraryMessage,
  writeSteamMessage,
} from "./steam-store-protobuf.js";

export type SteamStoreSession = {
  steamId64: string;
  fetch: typeof fetch;
};

export class SteamWebApiHttpError extends Error {
  constructor(
    public readonly status: number,
    public readonly body: unknown = null,
    public readonly retryAfterSeconds: number | null = null
  ) {
    super(`steam-web-api-http-${status}`);
    this.name = "SteamWebApiHttpError";
  }
}

const STEAM_STORE_ORIGIN = "https://store.steampowered.com";

const callSteamStore = async (
  session: SteamStoreSession,
  path: string,
  schema: Parameters<typeof readSteamMessage>[1],
  request: ReturnType<typeof writeSteamMessage>,
  signal?: AbortSignal
) => {
  const url = new URL(`/um/${path}/`, STEAM_STORE_ORIGIN);
  url.searchParams.set(
    "input_protobuf_encoded",
    Buffer.from(request.finish()).toString("base64")
  );

  const response = await session.fetch(url, {
    signal,
    credentials: "include",
    redirect: "manual",
    headers: { Accept: "application/octet-stream" },
  });
  const result = response.headers.get("x-eresult");
  const errorMessage = response.headers.get("x-error_message");
  const retryAfter = response.headers.get("retry-after")?.trim();
  const retryAfterSeconds =
    retryAfter && /^\d+$/.test(retryAfter) ? Number(retryAfter) : null;

  if (
    response.status === 0 ||
    (response.status >= 300 && response.status < 400) ||
    result === "21" ||
    (result === "8" && errorMessage === "Token is required but was not set.")
  ) {
    throw new SteamWebApiHttpError(401);
  }
  if (!response.ok)
    throw new SteamWebApiHttpError(response.status, null, retryAfterSeconds);
  if (result === "15") throw new SteamWebApiHttpError(403);
  if (result === "84")
    throw new SteamWebApiHttpError(429, null, retryAfterSeconds);
  if (
    result !== "1" ||
    response.headers.get("content-type")?.split(";")[0] !==
      "application/octet-stream"
  ) {
    throw new Error(
      `Steam Store request failed (${path}, result ${result ?? "missing"})`
    );
  }

  return readSteamMessage(new Uint8Array(await response.arrayBuffer()), schema);
};

const ownedGamesRequest = (steamId64: string, steamAppId?: string) => {
  const request = writeSteamMessage([
    [1, BigInt(steamId64)],
    [2, 1],
    [3, 1],
  ]);
  if (steamAppId !== undefined)
    request.tag(4, WireType.Varint).uint32(Number(steamAppId));
  return request;
};

export const fetchSteamOwnedGames = async (
  session: SteamStoreSession,
  signal?: AbortSignal
) => {
  const response = await callSteamStore(
    session,
    "Player/GetOwnedGames",
    ownedGamesMessage,
    ownedGamesRequest(session.steamId64),
    signal
  );
  const games = Array.isArray(response.games) ? response.games : [];
  if (response.game_count !== games.length)
    throw new Error("Incomplete Steam library response");
  return { games };
};

export const fetchSteamOwnedGame = (
  session: SteamStoreSession,
  steamAppId: string,
  signal?: AbortSignal
) =>
  callSteamStore(
    session,
    "Player/GetOwnedGames",
    ownedGamesMessage,
    ownedGamesRequest(session.steamId64, steamAppId),
    signal
  );

export const fetchSteamGameAchievementSchema = (
  session: SteamStoreSession,
  steamAppId: string,
  signal?: AbortSignal
) =>
  callSteamStore(
    session,
    "Player/GetGameAchievements",
    achievementsMessage,
    writeSteamMessage([
      [1, Number(steamAppId)],
      [2, "english"],
    ]),
    signal
  );

export const fetchSteamFamilyGroupForUser = (
  session: SteamStoreSession,
  signal?: AbortSignal
) =>
  callSteamStore(
    session,
    "FamilyGroups/GetFamilyGroupForUser",
    familyGroupMessage,
    writeSteamMessage([[1, BigInt(session.steamId64)]]),
    signal
  );

export const fetchSteamSharedLibraryApps = (
  session: SteamStoreSession,
  familyGroupId: string,
  signal?: AbortSignal
) =>
  callSteamStore(
    session,
    "FamilyGroups/GetSharedLibraryApps",
    sharedLibraryMessage,
    writeSteamMessage([[5, "english"]])
      .tag(1, WireType.Bit64)
      .fixed64(familyGroupId),
    signal
  );

export const fetchSteamFamilyPlaytimeSummary = (
  session: SteamStoreSession,
  familyGroupId: string,
  signal?: AbortSignal
) =>
  callSteamStore(
    session,
    "FamilyGroups/GetPlaytimeSummary",
    familyPlaytimeMessage,
    writeSteamMessage([]).tag(1, WireType.Bit64).fixed64(familyGroupId),
    signal
  );

export const fetchSteamLastPlayedTimes = (
  session: SteamStoreSession,
  signal?: AbortSignal
) =>
  callSteamStore(
    session,
    "Player/ClientGetLastPlayedTimes",
    lastPlayedMessage,
    writeSteamMessage([]),
    signal
  );
