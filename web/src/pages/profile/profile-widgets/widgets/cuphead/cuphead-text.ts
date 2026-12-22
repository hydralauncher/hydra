import { useTranslation } from "react-i18next";
import { CUPHEAD_DEATH_QUOTES, CUPHEAD_TEXT } from "./cuphead-game-text";

export interface CupheadText {
  lang: "en" | "pt";
  game: (key: string) => string;
  level: (key: string) => string;
  item: (key: string, part: "name" | "subtext" | "description") => string;
  quote: (key: string) => string | null;
  number: (value: number) => string;
}

export function useCupheadText(): CupheadText {
  const { i18n } = useTranslation();
  const lang = i18n.language?.toLowerCase().startsWith("pt") ? "pt" : "en";
  const table = CUPHEAD_TEXT[lang];
  const read = (key: string) => table[key] ?? CUPHEAD_TEXT.en[key] ?? "";
  const formatter = new Intl.NumberFormat(lang === "pt" ? "pt-BR" : "en-US");
  return {
    lang,
    game: (key) => read(`G_${key}`),
    level: (key) => read(`L_${key}`) || key,
    item: (key, part) => read(`I_${key}_${part}`),
    quote: (key) => {
      const quote = CUPHEAD_DEATH_QUOTES[key];
      if (!quote) return null;
      return lang === "pt" ? quote[1] : quote[0];
    },
    number: (value) => formatter.format(value),
  };
}
