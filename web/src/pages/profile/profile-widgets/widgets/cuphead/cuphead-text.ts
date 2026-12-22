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
  const pick = lang === "pt" ? 1 : 0;
  const read = (key: string) => CUPHEAD_TEXT[key]?.[pick] ?? "";
  const formatter = new Intl.NumberFormat(lang === "pt" ? "pt-BR" : "en-US");
  return {
    lang,
    game: (key) => read(`G_${key}`),
    level: (key) => read(`L_${key}`) || key,
    item: (key, part) => read(`I_${key}_${part}`),
    quote: (key) => {
      return CUPHEAD_DEATH_QUOTES[key]?.[pick] ?? null;
    },
    number: (value) => formatter.format(value),
  };
}
