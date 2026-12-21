import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import {
  DECK_DESCRIPTIONS,
  HANDS,
  HAND_DESCRIPTIONS,
  HIGH_SCORES,
  LABELS,
  NAMES,
  SETS,
  STAKE_DESCRIPTIONS,
} from "./balatro-game-text";

type Pair = readonly [string, string];

const STYLE_CODE = /\{[A-Za-z]+:[^{}]*\}|\{\}/g;
const BRACED_TEXT = /\{([^{}:]+)\}/g;

const cleanGameText = (value: string) =>
  value.replace(STYLE_CODE, "").replace(BRACED_TEXT, "($1)");

export interface BalatroText {
  pt: boolean;
  T: (en: string, pt: string) => string;
  name: (id: string) => string;
  hand: (id: string) => string;
  handDescription: (id: string) => string;
  label: (key: string) => string;
  highScore: (key: string) => string;
  set: (key: string) => string;
  deckDescription: (id: string) => string;
  stakeDescription: (id: string) => string;
  num: (value: number) => string;
  plural: (count: number, en: [string, string], pt: [string, string]) => string;
}

export function useBalatroText(): BalatroText {
  const { i18n } = useTranslation();
  const pt = (i18n.language || "en").toLowerCase().startsWith("pt");
  return useMemo(() => {
    const pick = (table: Readonly<Record<string, Pair>>, key: string) =>
      cleanGameText(table[key]?.[pt ? 1 : 0] ?? key);
    const describe = (table: Readonly<Record<string, Pair>>, key: string) =>
      cleanGameText(table[key]?.[pt ? 1 : 0] ?? "");
    const format = new Intl.NumberFormat(pt ? "pt-BR" : "en-US");
    return {
      pt,
      T: (en, ptText) => (pt ? ptText : en),
      name: (id) => pick(NAMES, id),
      hand: (id) => pick(HANDS, id),
      handDescription: (id) => describe(HAND_DESCRIPTIONS, id),
      label: (key) => pick(LABELS, key),
      highScore: (key) => pick(HIGH_SCORES, key),
      set: (key) => pick(SETS, key),
      deckDescription: (id) => describe(DECK_DESCRIPTIONS, id),
      stakeDescription: (id) => describe(STAKE_DESCRIPTIONS, id),
      num: (value) => format.format(value),
      plural: (count, en, ptWords) => {
        const words = pt ? ptWords : en;
        return `${count} ${count === 1 ? words[0] : words[1]}`;
      },
    };
  }, [pt]);
}
