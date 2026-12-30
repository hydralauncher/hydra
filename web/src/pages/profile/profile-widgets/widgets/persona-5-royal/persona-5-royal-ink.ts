import { hasFailed, readSheet } from "./persona-5-royal-atlas";
import type { Game } from "./persona-5-royal-game";
import type { SpriteRect } from "./persona-5-royal-names";

const MAX_STAMPS = 900;
const SPACE_EM = 0.27;
const UNKNOWN_EM = 0.5;
const KERNING_EM = 0.036;
const FONT_EM = 0.62;
const MAX_PIXEL_RATIO = 3;

const stamps = new Map<string, HTMLCanvasElement>();

export type InkGame = Pick<Game, "sprite" | "art">;

function paintStamp(sheet: HTMLImageElement, rect: SpriteRect, color: string) {
  const [, x, y, w, h] = rect;
  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const context = canvas.getContext("2d");
  if (!context) return null;
  context.drawImage(sheet, x, y, w, h, 0, 0, w, h);
  context.globalCompositeOperation = "source-in";
  context.fillStyle = color;
  context.fillRect(0, 0, w, h);
  return canvas;
}

export function stampOf({ sprite, art }: InkGame, id: string, color: string) {
  const rect = sprite(id);
  const src = rect && art.item(`a${rect[0]}`) ? art.src(`a${rect[0]}`) : null;
  if (!rect || !src) return null;
  const key = [src, ...rect, color].join("|");
  const known = stamps.get(key);
  if (known) return known;
  const sheet = readSheet(src);
  const stamp = sheet && paintStamp(sheet, rect, color);
  if (!stamp) return null;
  if (stamps.size >= MAX_STAMPS) stamps.clear();
  stamps.set(key, stamp);
  return stamp;
}

export function lostDigit({ sprite, art }: InkGame, id: string) {
  const rect = sprite(id);
  const src = rect && art.src(`a${rect[0]}`);
  const digit = id.split(":")[1] ?? "";
  return src && hasFailed(src) && /^\d+$/.test(digit) ? digit : null;
}

interface Glyph {
  char: string;
  id: string | null;
  w: number;
}

export function readGlyphs(
  { sprite }: InkGame,
  text: string,
  h: number,
  sets: readonly string[]
): Glyph[] {
  return Array.from(text).map((char) => {
    if (char === " ") return { char, id: null, w: h * SPACE_EM };
    const set = sets.find((name) => sprite(`${name}:${char}`));
    const rect = set && sprite(`${set}:${char}`);
    if (!rect) return { char, id: null, w: h * UNKNOWN_EM };
    return {
      char,
      id: `${set}:${char}`,
      w: (rect[3] * h) / rect[4] - h * KERNING_EM,
    };
  });
}

export const glyphsWidth = (glyphs: readonly Glyph[]) =>
  glyphs.reduce((sum, { w }) => sum + w, 0);

export function drawGlyphs(
  context: CanvasRenderingContext2D,
  game: InkGame,
  glyphs: readonly Glyph[],
  { x, top, h, color }: { x: number; top: number; h: number; color: string }
) {
  let left = x;
  glyphs.forEach(({ char, id, w }) => {
    const stamp = id && stampOf(game, id, color);
    if (stamp) {
      const bleed = h * KERNING_EM;
      context.drawImage(stamp, left - bleed / 2, top, w + bleed, h);
    } else if (char !== " ") {
      context.fillStyle = color;
      context.font = `700 ${h * FONT_EM}px sans-serif`;
      context.textBaseline = "middle";
      context.fillText(char, left, top + h / 2);
    }
    left += w;
  });
}

export const inkRatio = (scale: number) =>
  Math.min(MAX_PIXEL_RATIO, Math.max(1, window.devicePixelRatio)) * scale;
