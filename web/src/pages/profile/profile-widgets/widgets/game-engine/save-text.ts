import type { Raw } from "../slot-game/raw-read";

const MAX_LENGTH = 120;
const MARKUP = /[<>"`]/g;

const isControl = (character: string) => {
  const code = character.codePointAt(0) ?? 0;
  return code < 32 || (code >= 127 && code < 160);
};

export const cleanText = (value: unknown): string =>
  typeof value === "string"
    ? [...value.replaceAll(MARKUP, "")]
        .filter((character) => !isControl(character))
        .slice(0, MAX_LENGTH)
        .join("")
        .trim()
    : "";

export const readText = (source: Raw, key: string): string =>
  cleanText(source[key]);

export const titleCase = (value: string): string =>
  value.charAt(0).toUpperCase() + value.slice(1);
