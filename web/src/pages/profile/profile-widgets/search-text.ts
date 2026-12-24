export const ENGLISH = "en";

const PLAIN_LETTERS: Readonly<Record<string, string>> = {
  ß: "ss",
  æ: "ae",
  œ: "oe",
  ø: "o",
  đ: "d",
  ð: "d",
  ł: "l",
  ı: "i",
};

export const toSearchText = (text: string) =>
  text
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .toLowerCase()
    .replace(/[™®©'‘’]/g, "")
    .replace(/[ßæœøđðłı]/g, (letter) => PLAIN_LETTERS[letter])
    .replace(/[\s\-–—:._]+/g, " ")
    .trim();

export function matchesSearch(
  needle: string,
  texts: readonly (string | null | undefined)[]
) {
  const words = needle.split(" ");
  return texts.some((text) => {
    if (!text) return false;
    const searched = toSearchText(text);
    return words.every((word) => searched.includes(word));
  });
}

export const isEnglish = (language: string) =>
  language.toLowerCase().split("-")[0] === ENGLISH;
