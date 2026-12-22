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

const SCIENTIFIC_FROM = 1e11;

type Pair = readonly [string, string];

const STYLE_CODE = /\{[A-Za-z]+:[^{}]*\}|\{\}/g;
const BRACED_TEXT = /\{([^{}:]+)\}/g;

const cleanGameText = (value: string) =>
  value.replace(STYLE_CODE, "").replace(BRACED_TEXT, "($1)");

export interface BalatroText {
  pt: boolean;
  t: (key: string, options?: Record<string, unknown>) => string;
  name: (id: string) => string;
  hand: (id: string) => string;
  handDescription: (id: string) => string;
  label: (key: string) => string;
  highScore: (key: string) => string;
  set: (key: string) => string;
  deckDescription: (id: string) => string;
  stakeDescription: (id: string) => string;
  num: (value: number) => string;
  score: (value: number) => string;
}

export function useBalatroText(): BalatroText {
  const { t, i18n } = useTranslation("user_profile");
  const pt = (i18n.language || "en").toLowerCase().startsWith("pt");
  return useMemo(() => {
    const pick = (table: Readonly<Record<string, Pair>>, key: string) =>
      cleanGameText(table[key]?.[pt ? 1 : 0] ?? key);
    const describe = (table: Readonly<Record<string, Pair>>, key: string) =>
      cleanGameText(table[key]?.[pt ? 1 : 0] ?? "");
    const format = new Intl.NumberFormat(pt ? "pt-BR" : "en-US");
    return {
      pt,
      t: (key, options) => t(key, options ?? {}),
      name: (id) => pick(NAMES, id),
      hand: (id) => pick(HANDS, id),
      handDescription: (id) => describe(HAND_DESCRIPTIONS, id),
      label: (key) => pick(LABELS, key),
      highScore: (key) => pick(HIGH_SCORES, key),
      set: (key) => pick(SETS, key),
      deckDescription: (id) => describe(DECK_DESCRIPTIONS, id),
      stakeDescription: (id) => describe(STAKE_DESCRIPTIONS, id),
      num: (value) => format.format(value),
      score: (value) =>
        value >= SCIENTIFIC_FROM
          ? value.toExponential(3).replace("e+", "e")
          : format.format(value),
    };
  }, [pt, t]);
}
