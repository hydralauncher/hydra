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

export const readSteamMessage = (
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

export const writeSteamMessage = (fields: SteamField[]) => {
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

export const ownedGamesMessage: Message = {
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

export const lastPlayedMessage: Message = {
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

export const familyGroupMessage: Message = {
  1: ["family_groupid", "id"],
  2: ["is_not_member_of_any_group", "bool"],
};

export const sharedLibraryMessage: Message = {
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

export const familyPlaytimeMessage: Message = {
  1: ["entries", playtimeEntry],
  2: ["entries_by_owner", playtimeEntry],
};

export const achievementsMessage: Message = {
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
