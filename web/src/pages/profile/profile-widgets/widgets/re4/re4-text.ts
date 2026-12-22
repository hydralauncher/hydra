import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import type { Re4Save } from "./re4-types";

const SEPARATE_WAYS = "sw-";
const MAX_CLOCK_SECONDS = 359_999;

const two = (value: number) => String(value).padStart(2, "0");

export const clock = (seconds: number) => {
  const total = Math.min(MAX_CLOCK_SECONDS, Math.floor(seconds));
  return [Math.floor(total / 3600), Math.floor(total / 60) % 60, total % 60]
    .map(two)
    .join(":");
};

export const isSeparateWays = (chapter: string) =>
  chapter.startsWith(SEPARATE_WAYS);

export const chapterLabel = (chapter: string) =>
  isSeparateWays(chapter) ? chapter.slice(SEPARATE_WAYS.length) : chapter;

export function useRe4Text() {
  const { t, i18n } = useTranslation("user_profile");
  return useMemo(() => {
    const format = new Intl.NumberFormat(i18n.language);
    const chapterName = (chapter: string) =>
      t(
        isSeparateWays(chapter)
          ? "widget_re4_separate_ways_chapter"
          : "widget_re4_chapter",
        { chapter: chapterLabel(chapter) }
      );
    const saveName = ({ kind, chapter }: Re4Save) => {
      if (kind === "corrupt") return t("widget_re4_save_corrupt");
      if (kind === "new_round") return t("widget_re4_save_cleared");
      if (kind === "final") return t("widget_re4_save_final");
      return chapter ? chapterName(chapter) : t("widget_re4_save_unknown");
    };
    return {
      t,
      number: (value: number) => format.format(value),
      chapterName,
      saveName,
      saveSummary: (save: Re4Save) =>
        save.kind === "corrupt"
          ? saveName(save)
          : t("widget_re4_save_summary", {
              name: saveName(save),
              time: clock(save.playtimeSeconds),
              round: save.round,
              difficulty: t(
                save.professional
                  ? "widget_re4_professional"
                  : "widget_re4_normal"
              ),
            }),
    };
  }, [t, i18n.language]);
}

export type Re4Text = ReturnType<typeof useRe4Text>;
