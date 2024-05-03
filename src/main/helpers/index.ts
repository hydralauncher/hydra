import {
  removeReleaseYearFromName,
  removeSymbolsFromName,
  removeSpecialEditionFromName,
  sourceNineFormatter,
  sourceFiveFormatter,
  sourceOneFormatter,
  removeDuplicateSpaces,
  sourceTwoFormatter,
  removeTrash,
  sourceThreeFormatter,
  tinyRepacksFormatter,
  gogFormatter,
  sourceSixFormatter,
} from "./formatters";
import { months, repackers } from "../constants";

export const pipe =
  <T>(...fns: ((arg: T) => any)[]) =>
  (arg: T) =>
    fns.reduce((prev, fn) => fn(prev), arg);

export const formatName = pipe<string>(
  removeTrash,
  removeReleaseYearFromName,
  removeSymbolsFromName,
  removeSpecialEditionFromName,
  removeDuplicateSpaces,
  (str) => str.trim()
);

export const repackerFormatter: Record<
  (typeof repackers)[number],
  (title: string) => string
> = {
  sourceTwo: sourceTwoFormatter,
  "sourceNine": sourceNineFormatter,
  sourceFive: sourceFiveFormatter,
  sourceOne: sourceOneFormatter,
  sourceThree: sourceThreeFormatter,
  CPG: (title: string) => title,
  TinyRepacks: tinyRepacksFormatter,
  GOG: gogFormatter,
  sourceSix: sourceSixFormatter,
};

export const formatUploadDate = (str: string) => {
  const date = new Date();

  const [month, day, year] = str.split(" ");

  date.setMonth(months.indexOf(month.replace(".", "")));
  date.setDate(Number(day.substring(0, 2)));
  date.setFullYear(Number("20" + year.replace("'", "")));
  date.setHours(0, 0, 0, 0);

  return date;
};

export const getSteamAppAsset = (
  category: "library" | "hero" | "logo" | "icon",
  objectID: string,
  clientIcon?: string
) => {
  if (category === "library")
    return `https://steamcdn-a.akamaihd.net/steam/apps/${objectID}/header.jpg`;

  if (category === "hero")
    return `https://steamcdn-a.akamaihd.net/steam/apps/${objectID}/library_hero.jpg`;

  if (category === "logo")
    return `https://cdn.cloudflare.steamstatic.com/steam/apps/${objectID}/logo.png`;

  return `https://cdn.cloudflare.steamstatic.com/steamcommunity/public/images/apps/${objectID}/${clientIcon}.ico`;
};

export const getFileBuffer = async (url: string) =>
  fetch(url, { method: "GET" }).then((response) =>
    response.arrayBuffer().then((buffer) => Buffer.from(buffer))
  );

export const getImageBase64 = async (url: string) =>
  getFileBuffer(url).then((buffer) => {
    return `data:image/jpeg;base64,${Buffer.from(buffer).toString("base64")}`;
  });

export * from "./formatters";
export * from "./ps";
