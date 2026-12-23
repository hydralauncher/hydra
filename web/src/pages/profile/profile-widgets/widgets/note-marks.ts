export type NoteMark = "bold" | "italic";

export interface NoteSegment {
  text: string;
  mark: NoteMark | null;
}

const LINK = String.raw`(?:https?:\/\/|www\.|[\w-]+(?:\.[\w-]+)+\/)\S*`;
const BOLD = String.raw`\*\*([^\S\n]*[^\s*][^*\n]*)\*\*`;
const ITALIC = String.raw`(?<![\p{L}\p{N}_])_(?!\s)([^_\n]+)(?<!\s)_(?![\p{L}\p{N}_])`;
const TOKENS = new RegExp(`${LINK}|${BOLD}|${ITALIC}`, "gu");

export function noteSegments(text: string): NoteSegment[] {
  const segments: NoteSegment[] = [];
  let end = 0;
  for (const match of text.matchAll(TOKENS)) {
    const [whole, bold, italic] = match;
    const marked = bold ?? italic;
    if (marked === undefined) continue;
    if (match.index > end) {
      segments.push({ text: text.slice(end, match.index), mark: null });
    }
    segments.push({ text: marked, mark: bold ? "bold" : "italic" });
    end = match.index + whole.length;
  }
  if (end < text.length) segments.push({ text: text.slice(end), mark: null });
  return segments;
}

export const withoutMarks = (text: string) =>
  noteSegments(text)
    .map((segment) => segment.text)
    .join("");
