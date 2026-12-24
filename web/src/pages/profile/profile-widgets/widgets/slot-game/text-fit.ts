export interface GlyphWidths {
  digit: number;
  small: number;
  capital: number;
  chars: Readonly<Record<string, number>>;
}

/** Sizes text from the glyph widths of a font, in em, without measuring it. */
export function createTextFit({ digit, small, capital, chars }: GlyphWidths) {
  const charEm = (char: string) => {
    const known = chars[char];
    if (known) return known;
    if (char >= "0" && char <= "9") return digit;
    return char === char.toLowerCase() ? small : capital;
  };

  const textEm = (text: string) =>
    Array.from(text).reduce((sum, char) => sum + charEm(char), 0);

  /** The largest font size, up to `max`, that keeps the text on one line. */
  const fitFont = (text: string, width: number, max: number) =>
    Math.min(max, Math.floor(width / Math.max(textEm(text), 0.1)));

  /** The same for a text that may wrap: its shortest split into two lines. */
  const fitWrapped = (text: string, width: number, max: number) => {
    const words = text.split(" ");
    const splits = words.map((_, index) =>
      Math.max(
        textEm(words.slice(0, index).join(" ")),
        textEm(words.slice(index).join(" "))
      )
    );
    return Math.min(
      max,
      Math.floor(width / Math.max(Math.min(...splits), 0.1))
    );
  };

  return { fitFont, fitWrapped };
}
