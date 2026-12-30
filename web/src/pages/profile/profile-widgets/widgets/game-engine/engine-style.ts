import type { EngineFont, EngineLook } from "./engine-types";

const sheets = new Map<string, CSSStyleSheet>();
const fonts = new Map<string, FontFace>();

const withBase = (text: string, base: string) =>
  text.replaceAll(
    /url\((["']?)((?:img|assets|fonts)\/[^"')]+)\1\)/g,
    (_, _quote, path: string) => `url("${base}/${path}")`
  );

export function engineSheet(look: EngineLook, base: string): CSSStyleSheet {
  const key = `${base}\n${look.css}`;
  const known = sheets.get(key);
  if (known) return known;
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(withBase(look.css, base));
  sheets.set(key, sheet);
  return sheet;
}

export async function loadEngineFonts(
  list: readonly EngineFont[] | undefined,
  base: string
): Promise<void> {
  const downloads: Promise<unknown>[] = [];
  for (const { family, source, weight, style } of list ?? []) {
    const key = `${base} ${family} ${weight} ${style}`;
    const known = fonts.get(key);
    const font =
      known ??
      new FontFace(family, withBase(source, base), {
        weight: weight ?? "normal",
        style: style ?? "normal",
        display: "swap",
      });
    if (!known) {
      fonts.set(key, font);
      document.fonts.add(font);
    }
    if (source.includes("url(")) downloads.push(font.load());
  }
  await Promise.allSettled(downloads);
}
