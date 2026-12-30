export interface GameLanguage {
  id: string;
  locale: string;
}

const TRADITIONAL_CHINESE = /hant|tw|hk|mo/i;

export function createLanguagePicker(languages: readonly GameLanguage[]) {
  const find = (test: (locale: string) => boolean) =>
    languages.find(({ locale }) => test(locale.toLowerCase()));

  const pickLanguage = (wanted: string): string => {
    const locale = wanted.toLowerCase().replace("_", "-");
    const [root] = locale.split("-");
    const chinese = TRADITIONAL_CHINESE.test(locale) ? "zh-hant" : "zh-hans";
    const match =
      find((known) => known === locale) ??
      (root === "zh" ? find((known) => known === chinese) : undefined) ??
      find((known) => known === root) ??
      find((known) => known.split("-")[0] === root);
    return match?.id ?? "en";
  };

  const localeOf = (id: string): string =>
    languages.find((language) => language.id === id)?.locale ?? "en";

  return { pickLanguage, localeOf };
}
