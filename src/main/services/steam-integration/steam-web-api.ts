import { BinaryReader, BinaryWriter, WireType } from "@bufbuild/protobuf/wire";

const scalarFields = {
  number: [WireType.Varint, (reader: BinaryReader) => reader.uint32()],
  int: [WireType.Varint, (reader: BinaryReader) => reader.int32()],
  bool: [WireType.Varint, (reader: BinaryReader) => reader.bool()],
  string: [WireType.LengthDelimited, (reader: BinaryReader) => reader.string()],
  id: [WireType.Varint, (reader: BinaryReader) => String(reader.uint64())],
  fixedId: [WireType.Bit64, (reader: BinaryReader) => String(reader.fixed64())],
} as const;

type Message = Record<
  number,
  readonly [string, keyof typeof scalarFields | Message]
>;

const readSteamMessage = (
  bytes: Uint8Array,
  schema: Message
): Record<string, unknown> => {
  const reader = new BinaryReader(bytes);
  const message: Record<string, unknown> = {};

  while (reader.pos < reader.len) {
    const [field, wireType] = reader.tag();
    const entry = schema[field];
    if (!entry) {
      reader.skip(wireType, field);
      continue;
    }

    const [name, type] = entry;
    if (typeof type === "string") {
      const [expectedWireType, read] = scalarFields[type];
      if (wireType !== expectedWireType)
        throw new Error("Invalid Steam message");
      message[name] = read(reader);
    } else {
      if (wireType !== WireType.LengthDelimited)
        throw new Error("Invalid Steam message");
      const children = (message[name] ??= []) as Record<string, unknown>[];
      children.push(readSteamMessage(reader.bytes(), type));
    }
  }

  return message;
};

type SteamField = readonly [number, number | bigint | string];

const writeSteamMessage = (fields: SteamField[]) => {
  const writer = new BinaryWriter();
  for (const [field, value] of fields) {
    if (typeof value === "number")
      writer.tag(field, WireType.Varint).uint32(value);
    else if (typeof value === "bigint")
      writer.tag(field, WireType.Varint).uint64(value);
    else writer.tag(field, WireType.LengthDelimited).string(value);
  }
  return writer;
};

const ownedGamesMessage: Message = {
  1: ["game_count", "number"],
  2: [
    "games",
    {
      1: ["appid", "int"],
      2: ["name", "string"],
      4: ["playtime_forever", "int"],
      11: ["rtime_last_played", "number"],
      19: ["playtime_disconnected", "int"],
    },
  ],
};

const lastPlayedMessage: Message = {
  1: [
    "games",
    {
      1: ["appid", "int"],
      2: ["last_playtime", "number"],
      4: ["playtime_forever", "int"],
      5: ["first_playtime", "number"],
      15: ["playtime_disconnected", "number"],
    },
  ],
};

const familyGroupMessage: Message = {
  1: ["family_groupid", "id"],
  2: ["is_not_member_of_any_group", "bool"],
};

const sharedLibraryMessage: Message = {
  1: [
    "apps",
    {
      1: ["appid", "number"],
      6: ["name", "string"],
      10: ["exclude_reason", "int"],
      12: ["rt_last_played", "number"],
      13: ["rt_playtime", "number"],
      14: ["app_type", "int"],
    },
  ],
};

const playtimeEntry: Message = {
  1: ["steamid", "fixedId"],
  2: ["appid", "number"],
  3: ["first_played", "number"],
  4: ["latest_played", "number"],
  5: ["seconds_played", "number"],
};

const familyPlaytimeMessage: Message = {
  1: ["entries", playtimeEntry],
  2: ["entries_by_owner", playtimeEntry],
};

const achievementsMessage: Message = {
  1: [
    "achievements",
    {
      1: ["internal_name", "string"],
      2: ["localized_name", "string"],
      3: ["localized_desc", "string"],
      4: ["icon", "string"],
      5: ["icon_gray", "string"],
      6: ["hidden", "bool"],
    },
  ],
};

export type SteamStoreSession = {
  steamId64: string;
  request: (url: URL) => Promise<Response>;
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

  signal?.throwIfAborted();
  const response = await session.request(url);
  signal?.throwIfAborted();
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
  if ((response.game_count ?? 0) !== games.length)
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
