import type { WidgetSettings } from "../layout/layout-document";
import { enumValues, maxOf, readEnum, readText } from "../layout/layout-rules";

export const noteMaxLength = () => maxOf("note", "text", "maxLength");
export const noteTitleMaxLength = () => maxOf("note", "title", "maxLength");

export const NOTE_PAPERS = [
  { id: "cream", background: "#f1ead2", ink: "#2a2619" },
  { id: "rose", background: "#f3d6dc", ink: "#3a1f26" },
  { id: "mint", background: "#d3eee0", ink: "#18332a" },
  { id: "sky", background: "#d4e4f5", ink: "#1a2a3d" },
  { id: "lilac", background: "#e2dbf5", ink: "#271f3d" },
  { id: "ink", background: "#26262a", ink: "#f0f1f7" },
] as const;

export type NoteStyle = "plain" | "paper" | "highlight";
export type NoteSize = "s" | "m" | "l";
export type NoteAlign = "left" | "center" | "right";
export type NoteFont = "sans" | "mono" | "hand";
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

export const availablePapers = () => {
  const allowed = enumValues("note", "paper");
  return NOTE_PAPERS.filter((paper) => allowed.includes(paper.id));
};

export const readNoteSettings = (settings: WidgetSettings): NoteSettings => ({
  text: readText("note", "text", settings.text),
  title: readText("note", "title", settings.title),
  style: readEnum<NoteStyle>("note", "style", settings.style),
  paper: readEnum<NotePaper>("note", "paper", settings.paper),
  size: readEnum<NoteSize>("note", "size", settings.size),
  align: readEnum<NoteAlign>("note", "align", settings.align),
  font: readEnum<NoteFont>("note", "font", settings.font),
});

export function normalizeNoteSettings(
  settings: WidgetSettings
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
