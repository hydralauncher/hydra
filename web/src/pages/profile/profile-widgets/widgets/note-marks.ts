export type NoteMark = "bold" | "italic";

export interface NoteSegment {
  text: string;
  mark: NoteMark | null;
}

const LINK = String.raw`(?:https?:\/\/|www\.|[\w-]+(?:\.[\w-]+)+\/)\S*`;
const BOLD = String.raw`\*\*([^\S\n]*[^\s*][^*\n]*)\*\*`;
const ITALIC = String.raw`_([^_\s](?:[^_\n]*[^_\s])?)_(?![\p{L}\p{N}_])`;
const TOKENS = `${LINK}|${BOLD}|${ITALIC}`;
const WORD_END = /[\p{L}\p{N}_]$/u;

export function noteSegments(text: string): NoteSegment[] {
  const segments: NoteSegment[] = [];
  const tokens = new RegExp(TOKENS, "gu");
  let end = 0;
  for (let match = tokens.exec(text); match; match = tokens.exec(text)) {
    const [whole, bold, italic] = match;
    if (italic && WORD_END.test(text.slice(0, match.index))) {
      tokens.lastIndex = match.index + 1;
      continue;
    }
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
