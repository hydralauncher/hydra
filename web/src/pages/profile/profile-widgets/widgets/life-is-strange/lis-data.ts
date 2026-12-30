import {
  mapRecords,
  readFlag,
  readNum,
  readRecords,
  type Raw,
} from "../slot-game/raw-read";
import { isRecord } from "../slot-game/slot-section";

export const EPISODES = [1, 2, 3, 4, 5];
export const PHOTOS_PER_EPISODE = 10;
export const FINAL_EPISODE = EPISODES.length;
export const TOTAL_PHOTOS = EPISODES.length * PHOTOS_PER_EPISODE;
export const FIT_TITLE_PX = 14;
export const FIT_NAME_PX = 12;
export const WIDE_BOOK = { w: 708, h: 348 };
export const SQUARE_BOOK = { w: 348, h: 348 };

const str = (source: Raw, key: string): string => {
  const value = source[key];
  return typeof value === "string" ? value : "";
};

const strings = (value: unknown): string[] =>
  Array.isArray(value)
    ? value.filter((item): item is string => typeof item === "string")
    : [];

const outcomes = (value: unknown): Record<string, string> =>
  Object.fromEntries(
    Object.entries(isRecord(value) ? value : {}).filter(
      (entry): entry is [string, string] => typeof entry[1] === "string"
    )
  );

export interface SceneRef {
  id: string;
  name: string;
}

export interface Choice {
  id: string;
  episode: number;
  kind: string;
  outcome: string;
}

const scene = (item: Raw): SceneRef => ({
  id: str(item, "id"),
  name: str(item, "name"),
});

const choice = (item: Raw): Choice => ({
  id: str(item, "id"),
  episode: readNum(item, "episode"),
  kind: str(item, "kind"),
  outcome: str(item, "outcome"),
});

export const readJournal = (data: Raw) => ({
  entries: readNum(data, "entries"),
  scenes: mapRecords(data.scenes, scene),
  choices: outcomes(data.choices),
  moments: strings(data.moments),
});

export const readPhotos = (data: Raw) => ({
  episode: readNum(data, "episode", 1),
  photos: mapRecords(data.photos, (item) => ({
    id: str(item, "id"),
    episode: readNum(item, "episode"),
  })),
});

export const readChoices = (data: Raw) => {
  const choices = mapRecords(data.choices, choice);
  return choices.length ? { choices } : null;
};

export const readRewinds = (data: Raw) => {
  const total = readNum(data, "total");
  if (!total) return null;
  return {
    total,
    episodes: mapRecords(data.episodes, (item) => ({
      rewinds: readNum(item, "rewinds"),
      top: isRecord(item.top)
        ? { ...scene(item.top), rewinds: readNum(item.top, "rewinds") }
        : null,
    })),
  };
};

export const readCharacters = (data: Raw) => {
  const characters = mapRecords(data.characters, (item) => ({
    name: str(item, "name"),
    lines: readNum(item, "lines"),
    talked: readNum(item, "talked"),
    texts: readNum(item, "texts"),
  }));
  return characters.length ? { characters } : null;
};

export const readMessages = (data: Raw) => {
  const contacts = mapRecords(data.contacts, (item) => {
    const name = str(item, "name");
    if (!name) return null;
    return {
      name,
      received: readNum(item, "received"),
      read: readNum(item, "read"),
    };
  });
  if (!contacts.length) return null;
  return {
    received: readNum(data, "received"),
    read: readNum(data, "read"),
    contacts,
  };
};

export const readScenes = (data: Raw) => {
  const scenes = mapRecords(data.scenes, (item) => ({
    ...scene(item),
    episode: readNum(item, "episode"),
    seconds: readNum(item, "seconds"),
    rewinds: readNum(item, "rewinds"),
    hints: readNum(item, "hints"),
  }));
  if (!scenes.length) return null;
  const times = Array.isArray(data.episodePlayTimes)
    ? data.episodePlayTimes.map((value) =>
        typeof value === "number" ? value : 0
      )
    : [];
  return { scenes, times };
};

export const readEpisodes = (data: Raw) => ({
  playTime: readNum(data, "playTimeSeconds"),
  current: Math.min(FINAL_EPISODE, Math.max(1, readNum(data, "current", 1))),
  episodes: readRecords(data.episodes).map((item) => ({
    finished: readFlag(item, "finished"),
    playTime: readNum(item, "playTimeSeconds"),
    photos: readNum(item, "photos"),
    rewinds: readNum(item, "rewinds"),
    documents: readNum(item, "documents"),
  })),
});

export const readAlyssa = (data: Raw) => {
  const choices = mapRecords(data.choices, choice);
  return choices.length
    ? { choices, scenes: mapRecords(data.scenes, scene) }
    : null;
};

export const readLisa = (data: Raw) => {
  const choices = mapRecords(data.choices, choice);
  return choices.length
    ? { choices, overwatered: readFlag(data, "overwatered") }
    : null;
};
