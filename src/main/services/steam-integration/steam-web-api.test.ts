import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { BinaryReader, BinaryWriter, WireType } from "@bufbuild/protobuf/wire";
import {
  fetchSteamFamilyGroupForUser,
  fetchSteamFamilyPlaytimeSummary,
  fetchSteamGameAchievementSchema,
  fetchSteamLastPlayedTimes,
  fetchSteamOwnedGame,
  fetchSteamOwnedGames,
  fetchSteamSharedLibraryApps,
  SteamWebApiHttpError,
  type SteamStoreSession,
} from "./steam-web-api.ts";

const steamId64 = "76561198000000001";

const storeResponse = (writer: BinaryWriter, result = "1") =>
  new Response(writer.finish(), {
    headers: {
      "content-type": "application/octet-stream",
      "x-eresult": result,
    },
  });

const session = (request: SteamStoreSession["request"]): SteamStoreSession => ({
  steamId64,
  request,
});

const readRequest = (input: RequestInfo | URL, path: string) => {
  assert.ok(input instanceof URL);
  assert.equal(input.origin, "https://store.steampowered.com");
  assert.equal(input.pathname, `/um/${path}/`);
  assert.equal(input.searchParams.has("access_token"), false);
  const encoded = input.searchParams.get("input_protobuf_encoded");
  assert.notEqual(encoded, null);
  return new BinaryReader(Buffer.from(encoded!, "base64"));
};

describe("Steam Store library requests", () => {
  it("uses the authenticated Store session and preserves the Steam ID", async () => {
    const response = await fetchSteamOwnedGames(
      session(async (input) => {
        const reader = readRequest(input, "Player/GetOwnedGames");
        assert.deepEqual(reader.tag(), [1, WireType.Varint]);
        assert.equal(String(reader.uint64()), steamId64);
        const game = new BinaryWriter()
          .tag(1, WireType.Varint)
          .int32(620)
          .tag(2, WireType.LengthDelimited)
          .string("Portal 2")
          .tag(4, WireType.Varint)
          .int32(48)
          .tag(11, WireType.Varint)
          .uint32(1700000000);
        return storeResponse(
          new BinaryWriter()
            .tag(1, WireType.Varint)
            .uint32(1)
            .tag(2, WireType.LengthDelimited)
            .bytes(game.finish())
        );
      })
    );

    assert.deepEqual(response.games, [
      {
        appid: 620,
        name: "Portal 2",
        playtime_forever: 48,
        rtime_last_played: 1700000000,
      },
    ]);
  });

  it("uses the app filter for individual game syncs", async () => {
    await fetchSteamOwnedGame(
      session(async (input) => {
        const reader = readRequest(input, "Player/GetOwnedGames");
        for (let i = 0; i < 3; i++) {
          const [field, wireType] = reader.tag();
          reader.skip(wireType, field);
        }
        assert.deepEqual(reader.tag(), [4, WireType.Varint]);
        assert.equal(reader.uint32(), 620);
        return storeResponse(new BinaryWriter());
      }),
      "620"
    );
  });

  it("keeps the full family ID across the varint response and fixed64 request", async () => {
    const familyId = "9007199254740993";
    const group = await fetchSteamFamilyGroupForUser(
      session(async (input) => {
        const reader = readRequest(input, "FamilyGroups/GetFamilyGroupForUser");
        assert.deepEqual(reader.tag(), [1, WireType.Varint]);
        assert.equal(String(reader.uint64()), steamId64);
        return storeResponse(
          new BinaryWriter().tag(1, WireType.Varint).uint64(familyId)
        );
      })
    );
    assert.equal(group.family_groupid, familyId);
    await fetchSteamSharedLibraryApps(
      session(async (input) => {
        const reader = readRequest(input, "FamilyGroups/GetSharedLibraryApps");
        assert.deepEqual(reader.tag(), [5, WireType.LengthDelimited]);
        assert.equal(reader.string(), "english");
        assert.deepEqual(reader.tag(), [1, WireType.Bit64]);
        assert.equal(String(reader.fixed64()), familyId);
        return storeResponse(new BinaryWriter());
      }),
      familyId
    );
  });

  it("rejects an incomplete full library instead of publishing an empty snapshot", async () => {
    await assert.rejects(
      fetchSteamOwnedGames(
        session(async () =>
          storeResponse(new BinaryWriter().tag(1, WireType.Varint).uint32(1))
        )
      ),
      /Incomplete Steam library response/
    );
  });

  it("accepts a successful empty library when Steam omits the zero count", async () => {
    assert.deepEqual(
      await fetchSteamOwnedGames(
        session(async () => storeResponse(new BinaryWriter()))
      ),
      { games: [] }
    );
  });

  it("does not send an already-cancelled request", async () => {
    const controller = new AbortController();
    controller.abort();
    await assert.rejects(
      fetchSteamOwnedGames(
        session(async () => assert.fail("unexpected Store request")),
        controller.signal
      ),
      { name: "AbortError" }
    );
  });

  it("decodes account playtime and Family playtime without rounding Steam IDs", async () => {
    const playtime = await fetchSteamLastPlayedTimes(
      session(async (input) => {
        const reader = readRequest(input, "Player/ClientGetLastPlayedTimes");
        assert.equal(reader.len, 0);
        const game = new BinaryWriter()
          .tag(1, WireType.Varint)
          .int32(620)
          .tag(2, WireType.Varint)
          .uint32(1700000000)
          .tag(4, WireType.Varint)
          .int32(48);
        return storeResponse(
          new BinaryWriter()
            .tag(1, WireType.LengthDelimited)
            .bytes(game.finish())
        );
      })
    );
    assert.deepEqual(playtime, {
      games: [{ appid: 620, last_playtime: 1700000000, playtime_forever: 48 }],
    });

    const family = await fetchSteamFamilyPlaytimeSummary(
      session(async (input) => {
        const reader = readRequest(input, "FamilyGroups/GetPlaytimeSummary");
        assert.deepEqual(reader.tag(), [1, WireType.Bit64]);
        assert.equal(String(reader.fixed64()), "9007199254740993");
        const entry = new BinaryWriter()
          .tag(1, WireType.Bit64)
          .fixed64(steamId64)
          .tag(2, WireType.Varint)
          .uint32(620)
          .tag(5, WireType.Varint)
          .uint32(70);
        return storeResponse(
          new BinaryWriter()
            .tag(2, WireType.LengthDelimited)
            .bytes(entry.finish())
        );
      }),
      "9007199254740993"
    );
    assert.deepEqual(family, {
      entries_by_owner: [
        { steamid: steamId64, appid: 620, seconds_played: 70 },
      ],
    });
  });

  it("decodes the schema used to map achievement names", async () => {
    const schema = await fetchSteamGameAchievementSchema(
      session(async (input) => {
        const reader = readRequest(input, "Player/GetGameAchievements");
        assert.deepEqual(reader.tag(), [1, WireType.Varint]);
        assert.equal(reader.uint32(), 620);
        assert.deepEqual(reader.tag(), [2, WireType.LengthDelimited]);
        assert.equal(reader.string(), "english");
        const achievement = new BinaryWriter()
          .tag(1, WireType.LengthDelimited)
          .string("PORTAL_MASTER")
          .tag(2, WireType.LengthDelimited)
          .string("Portal Master")
          .tag(6, WireType.Varint)
          .bool(true);
        return storeResponse(
          new BinaryWriter()
            .tag(1, WireType.LengthDelimited)
            .bytes(achievement.finish())
        );
      }),
      "620"
    );
    assert.deepEqual(schema, {
      achievements: [
        {
          internal_name: "PORTAL_MASTER",
          localized_name: "Portal Master",
          hidden: true,
        },
      ],
    });
  });

  it("treats login HTML and Steam errors independently of HTTP success", async () => {
    await assert.rejects(
      fetchSteamOwnedGames(
        session(
          async () =>
            new Response("<html>Login</html>", {
              headers: { "content-type": "text/html" },
            })
        )
      ),
      /Steam Store request failed/
    );
    await assert.rejects(
      fetchSteamOwnedGames(
        session(async () => storeResponse(new BinaryWriter(), "21"))
      ),
      (error) => error instanceof SteamWebApiHttpError && error.status === 401
    );
    await assert.rejects(
      fetchSteamOwnedGames(
        session(
          async () =>
            new Response(null, {
              status: 429,
              headers: { "retry-after": "12" },
            })
        )
      ),
      (error) =>
        error instanceof SteamWebApiHttpError &&
        error.status === 429 &&
        error.retryAfterSeconds === 12
    );
  });
});
