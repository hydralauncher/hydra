import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { isRecord } from "../slot-game/slot-section";
import type { HadesSample } from "./hades-types";

export type HadesLang = "en" | "pt-BR";

export const HADES_UI_KEYS = {
  escapes: "widget_hades_ui_escapes",
  attempts: "widget_hades_ui_attempts",
  heatBest: "widget_hades_ui_heat_best",
  streak: "widget_hades_ui_streak",
  saved: "widget_hades_ui_saved",
  godMode: "widget_hades_ui_god_mode",
  ranks: "widget_hades_ui_ranks",
  keys: "widget_hades_ui_keys",
  of: "widget_hades_ui_of",
  fav: "widget_hades_ui_fav",
  chambers: "widget_hades_ui_chambers",
  companions: "widget_hades_ui_companions",
  bonds: "widget_hades_ui_bonds",
  forged: "widget_hades_ui_forged",
  hearts: "widget_hades_ui_hearts",
  notMet: "widget_hades_ui_not_met",
  noEscape: "widget_hades_ui_no_escape",
  noEscapeSub: "widget_hades_ui_no_escape_sub",
  runs: "widget_hades_ui_runs",
  fastest: "widget_hades_ui_fastest",
  heat: "widget_hades_ui_heat",
  weapon: "widget_hades_ui_weapon",
  fulfilled: "widget_hades_ui_fulfilled",
  ready: "widget_hades_ui_ready",
  caught: "widget_hades_ui_caught",
  equipped: "widget_hades_ui_equipped",
  level: "widget_hades_ui_level",
  locked: "widget_hades_ui_locked",
  rank: "widget_hades_ui_rank",
  noRecord: "widget_hades_ui_no_record",
  active: "widget_hades_ui_active",
  alternate: "widget_hades_ui_alternate",
  hammer: "widget_hades_ui_hammer",
  total: "widget_hades_ui_total",
  deaths: "widget_hades_ui_deaths",
  favGod: "widget_hades_ui_fav_god",
  picked: "widget_hades_ui_picked",
  noPicks: "widget_hades_ui_no_picks",
} as const;

export type HadesUiKey = keyof typeof HADES_UI_KEYS;

export type HadesLabelVars = Partial<Record<"a" | "b" | "n", string | number>>;

interface TextEntry {
  n?: string | null;
  d?: string | null;
}

type Category = Record<string, unknown>;

interface LangTable {
  [category: string]: Category | undefined;
}

export interface HadesGameText {
  str: Record<string, LangTable | undefined>;
  lines: Record<string, Partial<Record<HadesLang, string>> | undefined>;
}

const EMPTY_TEXT: HadesGameText = { str: {}, lines: {} };

const TEXT_RETRIES = 3;
const TEXT_RETRY_DELAY_MS = 5000;
const LOCAL_HOSTS = new Set(["localhost", "127.0.0.1", "[::1]"]);

const texts = new Map<string, Promise<HadesGameText | null>>();
const loadedTexts = new Map<string, HadesGameText>();

const trimBase = (base: string) => {
  let end = base.length;
  while (end > 0 && base[end - 1] === "/") end -= 1;
  return base.slice(0, end);
};

const isSafeBase = (base: string) => {
  try {
    const url = new URL(base, window.location.href);
    if (url.protocol === "https:") return true;
    return url.protocol === "http:" && LOCAL_HOSTS.has(url.hostname);
  } catch {
    return false;
  }
};

const isGameText = (value: unknown): value is HadesGameText =>
  isRecord(value) && isRecord(value.str) && isRecord(value.lines);

function loadText(base: string): Promise<HadesGameText | null> {
  const cached = texts.get(base);
  if (cached) return cached;
  const promise = fetch(`${base}/text.json`)
    .then((response) => (response.ok ? response.json() : null))
    .then((json: unknown) => {
      if (!isGameText(json)) return null;
      loadedTexts.set(base, json);
      return json;
    })
    .catch(() => null)
    .then((text) => {
      if (!text) texts.delete(base);
      return text;
    });
  texts.set(base, promise);
  return promise;
}

function useGameText(assetsBaseUrl: string): HadesGameText | null {
  const base = isSafeBase(assetsBaseUrl) ? trimBase(assetsBaseUrl) : "";
  const [state, setState] = useState<{
    base: string;
    text: HadesGameText;
  } | null>(() => {
    const text = base ? loadedTexts.get(base) : undefined;
    return text ? { base, text } : null;
  });

  useEffect(() => {
    if (!base) return;
    const known = loadedTexts.get(base);
    if (known) {
      setState((current) =>
        current?.base === base ? current : { base, text: known }
      );
      return;
    }
    let cancelled = false;
    let timer: number | undefined;
    const attempt = (tries: number) => {
      loadText(base)
        .then((next) => {
          if (cancelled) return;
          if (next) {
            setState({ base, text: next });
            return;
          }
          if (tries >= TEXT_RETRIES) {
            setState((current) =>
              current?.base === base ? current : { base, text: EMPTY_TEXT }
            );
            return;
          }
          timer = window.setTimeout(
            () => attempt(tries + 1),
            TEXT_RETRY_DELAY_MS * (tries + 1)
          );
        })
        .catch(() => undefined);
    };
    attempt(0);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [base]);

  if (!base) return EMPTY_TEXT;
  return state?.base === base ? state.text : null;
}

export interface LinePart {
  text: string;
  italic: boolean;
}

const TAG = /(<\/?i>)/g;

const stripTags = (html: string) => {
  let out = "";
  let inTag = false;
  for (const char of html) {
    if (char === "<") inTag = true;
    else if (char === ">" && inTag) inTag = false;
    else if (!inTag) out += char;
  }
  return out;
};

export const lineParts = (html: string): LinePart[] => {
  const parts: LinePart[] = [];
  let italic = false;
  for (const piece of html.split(TAG)) {
    if (piece === "<i>") italic = true;
    else if (piece === "</i>") italic = false;
    else if (piece) {
      parts.push({ text: stripTags(piece), italic });
    }
  }
  return parts;
};

export const plainLine = (html: string) => stripTags(html);

const SECONDS_PER_HOUR = 3600;
const SECONDS_PER_MINUTE = 60;
const MS_PER_SECOND = 1000;
const MID_DAY_HOUR = 12;

export interface HadesText {
  lang: HadesLang;
  ready: boolean;
  L: (key: HadesUiKey, vars?: HadesLabelVars) => string;
  T: (cat: string, id: string, field?: "n" | "d") => string | null;
  G: (key: string) => string;
  R: (cat: string, id: string) => string;
  line: (key: string) => string | null;
  godTitle: (id: string) => string;
  heardLines: (sample: HadesSample, godId: string, maxLen?: number) => string[];
  N: (value: number | null | undefined) => string;
  time: (seconds: number | null | undefined) => string;
  played: (timestamp: number) => string;
  date: (timestamp: number) => string;
}

const asEntry = (value: unknown): TextEntry | null =>
  isRecord(value) ? (value as TextEntry) : null;

export function useHadesText(assetsBaseUrl: string): HadesText {
  const { t, i18n } = useTranslation("user_profile");
  const game = useGameText(assetsBaseUrl);
  const lang: HadesLang = i18n.language?.toLowerCase().startsWith("pt")
    ? "pt-BR"
    : "en";
  const data = game ?? EMPTY_TEXT;
  const table = (code: string, cat: string): Category | undefined =>
    data.str[code]?.[cat];
  const lookup = (cat: string, id: string): unknown =>
    table(lang, cat)?.[id] ?? table("en", cat)?.[id];
  const formatter = new Intl.NumberFormat(lang);

  const N = (value: number | null | undefined) => formatter.format(value ?? 0);

  const time = (seconds: number | null | undefined) => {
    if (seconds === null || seconds === undefined) return "—";
    const total = Math.round(seconds);
    const hours = Math.floor(total / SECONDS_PER_HOUR);
    const minutes = Math.floor((total % SECONDS_PER_HOUR) / SECONDS_PER_MINUTE);
    const rest = total % SECONDS_PER_MINUTE;
    const secs = String(rest).padStart(2, "0");
    if (hours) return `${hours}:${String(minutes).padStart(2, "0")}:${secs}`;
    return `${minutes}:${secs}`;
  };

  const played = (timestamp: number) => {
    const moment = new Date(timestamp * MS_PER_SECOND);
    if (lang === "en") {
      let hours = moment.getHours();
      const meridiem = hours < MID_DAY_HOUR ? "AM" : "PM";
      hours = hours % MID_DAY_HOUR || MID_DAY_HOUR;
      const day = String(moment.getDate()).padStart(2, "0");
      const month = moment.toLocaleString("en-GB", { month: "short" });
      const minutes = String(moment.getMinutes()).padStart(2, "0");
      return `${day} ${month} ${moment.getFullYear()} ${String(hours).padStart(2, "0")}:${minutes}${meridiem}`;
    }
    return new Intl.DateTimeFormat(lang, {
      day: "2-digit",
      month: "short",
      year: "numeric",
      hour: "2-digit",
      minute: "2-digit",
    }).format(moment);
  };

  const line = (key: string) => {
    const entry = data.lines[key];
    return entry?.[lang] ?? entry?.en ?? null;
  };

  return {
    lang,
    ready: game !== null,
    L: (key, vars) => t(HADES_UI_KEYS[key], { ...vars }),
    T: (cat, id, field = "n") => {
      const own = asEntry(table(lang, cat)?.[id]);
      const english = asEntry(table("en", cat)?.[id]);
      return own?.[field] || english?.[field] || (field === "n" ? id : null);
    },
    G: (key) => {
      const own = table(lang, "game")?.[key];
      const english = table("en", "game")?.[key];
      if (typeof own === "string" && own) return own;
      return typeof english === "string" ? english : "";
    },
    R: (cat, id) => {
      const value = lookup(cat, id);
      return typeof value === "string" && value ? value : id;
    },
    line,
    godTitle: (id) => {
      const value = table(lang, "godTitle")?.[id];
      return typeof value === "string" ? value : "";
    },
    heardLines: (sample, godId, maxLen) =>
      (sample.heard[godId] ?? [])
        .map(line)
        .filter(
          (text): text is string =>
            Boolean(text) && (!maxLen || plainLine(text ?? "").length <= maxLen)
        ),
    N,
    time,
    played,
    date: (timestamp) =>
      new Intl.DateTimeFormat(lang, {
        day: "numeric",
        month: "short",
        year: "numeric",
      }).format(new Date(timestamp * MS_PER_SECOND)),
  };
}
