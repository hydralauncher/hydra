import type { WidgetSettings } from "../layout/layout-document";

export const NOTE_MAX_LENGTH = 280;
export const NOTE_TITLE_MAX_LENGTH = 32;
export const NOTE_STYLES = ["plain", "paper", "highlight"] as const;
export const NOTE_SIZES = ["s", "m", "l"] as const;
export const NOTE_ALIGNS = ["left", "center"] as const;
export const NOTE_FONTS = ["sans", "mono"] as const;

export const NOTE_PAPERS = [
  { id: "cream", background: "#f1ead2", ink: "#2a2619" },
  { id: "rose", background: "#f3d6dc", ink: "#3a1f26" },
  { id: "mint", background: "#d3eee0", ink: "#18332a" },
  { id: "sky", background: "#d4e4f5", ink: "#1a2a3d" },
  { id: "lilac", background: "#e2dbf5", ink: "#271f3d" },
  { id: "ink", background: "#26262a", ink: "#f0f1f7" },
] as const;

export type NoteStyle = (typeof NOTE_STYLES)[number];
export type NoteSize = (typeof NOTE_SIZES)[number];
export type NoteAlign = (typeof NOTE_ALIGNS)[number];
export type NoteFont = (typeof NOTE_FONTS)[number];
export type NotePaper = (typeof NOTE_PAPERS)[number]["id"];

export interface NoteSettings {
  text: string;
  title: string;
  style: NoteStyle;
  paper: NotePaper;
  size: NoteSize;
  align: NoteAlign;
  font: NoteFont;
}

const pick = <T extends string>(
  options: readonly T[],
  value: unknown,
  fallback: T,
): T => options.find((option) => option === value) ?? fallback;

const text = (value: unknown, max: number) =>
  typeof value === "string" ? value.slice(0, max) : "";

export const readNoteSettings = (settings: WidgetSettings): NoteSettings => ({
  text: text(settings.text, NOTE_MAX_LENGTH),
  title: text(settings.title, NOTE_TITLE_MAX_LENGTH),
  style: pick(NOTE_STYLES, settings.style, "plain"),
  paper: pick(
    NOTE_PAPERS.map((paper) => paper.id),
    settings.paper,
    "cream",
  ),
  size: pick(NOTE_SIZES, settings.size, "m"),
  align: pick(NOTE_ALIGNS, settings.align, "left"),
  font: pick(NOTE_FONTS, settings.font, "sans"),
});

export function normalizeNoteSettings(
  settings: WidgetSettings,
): WidgetSettings {
  const note = readNoteSettings(settings);
  return {
    ...(note.text.trim() ? { text: note.text } : {}),
    ...(note.title.trim() ? { title: note.title } : {}),
    style: note.style,
    ...(note.style === "paper" ? { paper: note.paper } : {}),
    size: note.size,
    align: note.align,
    font: note.font,
  };
}

export const paperOf = (id: NotePaper) =>
  NOTE_PAPERS.find((paper) => paper.id === id) ?? NOTE_PAPERS[0];
