import type { CSSProperties } from "react";

export interface GlyphStyle {
  file: (char: string) => string;
  width: number;
  height: number;
  tight: number;
  thousands?: number;
  overrides?: Readonly<Record<string, CSSProperties>>;
}

const FILE_NAMES: Readonly<Record<string, string>> = {
  "%": "percent",
  "-": "dash",
  ":": "colon",
};

export const glyphName = (char: string) => FILE_NAMES[char] ?? char;

export function Glyphs({
  text,
  style,
}: Readonly<{ text: string; style: GlyphStyle }>) {
  const { file, width, height, tight, thousands, overrides } = style;
  return (
    <span className="re4-glyphs">
      {Array.from(text).map((char, index) => {
        const isGroupStart =
          thousands !== undefined && (text.length - index) % 3 === 0;
        const gap = isGroupStart ? thousands : tight;
        return (
          <img
            key={index}
            src={file(char)}
            alt=""
            draggable={false}
            style={{
              width,
              height,
              marginLeft: index === 0 ? 0 : gap,
              ...overrides?.[char],
            }}
          />
        );
      })}
    </span>
  );
}
