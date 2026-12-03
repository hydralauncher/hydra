/**
 * Turns Steam's (English) minimum requirements HTML into the few numbers we can
 * compare against the user's hardware. Uses plain string handling so it runs
 * in the main process, which has no DOM.
 */

export interface ParsedRequirements {
  ramGb: number | null;
  vramGb: number | null;
  gpuNames: string[];
  is64BitOnly: boolean;
}

interface RequirementRow {
  label: string;
  value: string;
}

/** Sizes outside these bounds are not real requirements (typos, storage) */
const MAX_PLAUSIBLE_RAM_GB = 256;
const MIN_PLAUSIBLE_VRAM_GB = 0.125;
const MAX_PLAUSIBLE_VRAM_GB = 32;

/** Tags that separate requirement rows */
const LINE_BREAK_TAGS = new Set(["br", "li", "p", "ul"]);

const decodeEntities = (text: string) =>
  text
    .replace(/&nbsp;/gi, " ")
    .replace(/&amp;/gi, "&")
    .replace(/&lt;/gi, "<")
    .replace(/&gt;/gi, ">")
    .replace(/&quot;/gi, '"')
    .replace(/&#39;|&apos;/gi, "'");

/**
 * Removes tags in one linear pass, turning the tags that separate rows into
 * line breaks. A loop instead of a regex, so odd HTML cannot cause
 * backtracking.
 */
const stripTags = (html: string): string => {
  let text = "";
  let cursor = 0;

  while (cursor < html.length) {
    const open = html.indexOf("<", cursor);
    const close = open < 0 ? -1 : html.indexOf(">", open);
    if (close < 0) {
      text += html.slice(cursor);
      break;
    }

    text += html.slice(cursor, open);
    const tag = html
      .slice(open + 1, close)
      .trim()
      .replace(/^\//, "")
      .trim();
    const tagName = /^[a-z]+/i.exec(tag)?.[0].toLowerCase();
    if (tagName && LINE_BREAK_TAGS.has(tagName)) text += "\n";

    cursor = close + 1;
  }

  return text;
};

export const requirementsHtmlToLines = (html: string): string[] =>
  decodeEntities(stripTags(html))
    .split("\n")
    .map((line) => line.replace(/\s+/g, " ").trim())
    .filter(Boolean);

const toGb = (value: number, unit: string) =>
  /^m/i.test(unit) ? value / 1024 : value;

// Lines have single spaces only (see requirementsHtmlToLines), so " ?" is
// enough. No bare "G"/"M" units: they would read "GTX 960M" as 960 MB
const SIZE = String.raw`(\d{1,6}(?:[.,]\d{1,3})?) ?(gb|mb|gib|mib)`;
const SIZE_PATTERN = new RegExp(String.raw`${SIZE}\b`, "gi");

const readSizes = (text: string): number[] =>
  Array.from(text.matchAll(SIZE_PATTERN)).map((match) =>
    toGb(Number(match[1].replace(",", ".")), match[2])
  );

const EXPLICIT_VRAM_PATTERNS = [
  // "4GB+ of VRAM", "2 GB video memory", "1GB dedicated"
  new RegExp(
    String.raw`${SIZE}\+? ?(?:of )?(?:vram|video ?(?:ram|memory)|dedicated|graphics ?memory|gddr\d?)`,
    "gi"
  ),
  // "with 256 MB", "VRAM: 4 GB", "VRAM 4GB"
  new RegExp(String.raw`(?:with|vram:?|video memory:?) ?${SIZE}`, "gi"),
];

const readExplicitVram = (text: string): number[] =>
  EXPLICIT_VRAM_PATTERNS.flatMap((pattern) =>
    Array.from(text.matchAll(pattern)).map((match) =>
      toGb(Number(match[1].replace(",", ".")), match[2])
    )
  );

const splitLine = (line: string): RequirementRow | null => {
  const colon = line.indexOf(":");
  if (colon <= 0) return null;
  return {
    label: line.slice(0, colon).replaceAll("*", "").trim().toLowerCase(),
    value: line.slice(colon + 1).trim(),
  };
};

const isMemoryLabel = (label: string) =>
  /^(memory|ram|system memory)$/.test(label);

const isGraphicsLabel = (label: string) =>
  /^(graphics|graphics card|video|video card|gpu|video memory|vram)$/.test(
    label
  );

/** Graphics rows that only state memory, not a GPU model */
const isVideoMemoryLabel = (label: string) =>
  label === "video memory" || label === "vram";

const isOsLabel = (label: string) => /^(os|operating system)$/.test(label);

const SIZE_NOTE_PATTERN = /^\d{1,6}(?:[.,]\d{1,3})? ?(?:gb|mb)$/i;

/**
 * Drops parenthesized notes ("(DirectX 11)") but keeps size-only ones, since
 * they can name a variant: "GTX 1060 (3GB)". A loop instead of a regex, so an
 * unclosed parenthesis cannot cause backtracking.
 */
const stripParentheses = (value: string): string => {
  let text = "";
  let cursor = 0;

  while (cursor < value.length) {
    const open = value.indexOf("(", cursor);
    const close = open < 0 ? -1 : value.indexOf(")", open);
    if (close < 0) {
      text += value.slice(cursor);
      break;
    }

    const note = value.slice(open + 1, close).trim();
    text += value.slice(cursor, open);
    text += SIZE_NOTE_PATTERN.test(note) ? ` ${note} ` : " ";
    cursor = close + 1;
  }

  return text;
};

export const splitGpuAlternatives = (value: string): string[] =>
  stripParentheses(value)
    .split(/\/|\bor\b|[,;|]/i)
    .map((part) => part.replace(/\s+/g, " ").trim())
    .filter((part) => part.length > 1);

const readRam = (value: string): number | null => {
  const [size] = readSizes(value);
  if (size === undefined || size <= 0 || size > MAX_PLAUSIBLE_RAM_GB) {
    return null;
  }
  return size;
};

const readVram = ({ label, value }: RequirementRow): number | null => {
  // "GTX 1060 6GB" names a model variant, not a VRAM requirement, so only
  // sizes phrased as memory count ("4GB+ of VRAM", "with 256 MB")
  const sizes = (
    isVideoMemoryLabel(label) ? readSizes(value) : readExplicitVram(value)
  ).filter(
    (size) => size >= MIN_PLAUSIBLE_VRAM_GB && size <= MAX_PLAUSIBLE_VRAM_GB
  );
  return sizes.length > 0 ? Math.min(...sizes) : null;
};

const smallerOf = (a: number | null, b: number | null): number | null => {
  if (a === null) return b;
  if (b === null) return a;
  return Math.min(a, b);
};

const requires64Bit = (os: string) => {
  const value = os.toLowerCase();
  const mentions64 = /64[- ]?bit|x64/.test(value);
  const mentions32 = /32[- ]?bit|x86\b/.test(value);
  return mentions64 && !mentions32;
};

const applyRow = (result: ParsedRequirements, row: RequirementRow) => {
  if (isMemoryLabel(row.label)) {
    result.ramGb ??= readRam(row.value);
    return;
  }

  if (isGraphicsLabel(row.label)) {
    result.vramGb = smallerOf(result.vramGb, readVram(row));
    if (!isVideoMemoryLabel(row.label)) {
      result.gpuNames.push(...splitGpuAlternatives(row.value));
    }
    return;
  }

  if (isOsLabel(row.label) && requires64Bit(row.value)) {
    result.is64BitOnly = true;
  }
};

export const parseRequirements = (html: string): ParsedRequirements => {
  const result: ParsedRequirements = {
    ramGb: null,
    vramGb: null,
    gpuNames: [],
    is64BitOnly: false,
  };

  if (!html) return result;

  for (const line of requirementsHtmlToLines(html)) {
    if (/requires a 64-bit processor and operating system/i.test(line)) {
      result.is64BitOnly = true;
      continue;
    }

    const row = splitLine(line);
    if (row) applyRow(result, row);
  }

  return result;
};
