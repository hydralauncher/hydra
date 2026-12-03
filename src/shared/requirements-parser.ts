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

/** Sizes outside these bounds are not real requirements (typos, storage) */
const MAX_PLAUSIBLE_RAM_GB = 256;
const MIN_PLAUSIBLE_VRAM_GB = 0.125;
const MAX_PLAUSIBLE_VRAM_GB = 32;

const decodeEntities = (text: string) =>
  text
    .replace(/&nbsp;/gi, " ")
    .replace(/&amp;/gi, "&")
    .replace(/&lt;/gi, "<")
    .replace(/&gt;/gi, ">")
    .replace(/&quot;/gi, '"')
    .replace(/&#39;|&apos;/gi, "'");

export const requirementsHtmlToLines = (html: string): string[] =>
  decodeEntities(
    html
      .replace(/<\s*(br|\/li|li|\/p|p|\/ul|ul)\b[^>]*>/gi, "\n")
      .replace(/<[^>]+>/g, "")
  )
    .split("\n")
    .map((line) => line.replace(/\s+/g, " ").trim())
    .filter(Boolean);

const toGb = (value: number, unit: string) =>
  /^m/i.test(unit) ? value / 1024 : value;

// No bare "G"/"M" units: they would read "GTX 960M" as 960 MB
const SIZE_PATTERN = /(\d+(?:[.,]\d+)?)\s*(gb|mb|gib|mib)\b/gi;

const readSizes = (text: string): number[] =>
  Array.from(text.matchAll(SIZE_PATTERN)).map((match) =>
    toGb(Number(match[1].replace(",", ".")), match[2])
  );

const SIZE = String.raw`(\d+(?:[.,]\d+)?)\s*(gb|mb|gib|mib)\+?`;
const EXPLICIT_VRAM_PATTERNS = [
  // "4GB+ of VRAM", "2 GB video memory", "1GB dedicated"
  new RegExp(
    String.raw`${SIZE}\s*(?:of\s+)?(?:vram|video\s*(?:ram|memory)|dedicated|graphics\s*memory|gddr\d*)`,
    "gi"
  ),
  // "with 256 MB", "VRAM: 4 GB", "VRAM 4GB"
  new RegExp(String.raw`(?:with|vram:?|video memory:?)\s*${SIZE}`, "gi"),
];

const readExplicitVram = (text: string): number[] =>
  EXPLICIT_VRAM_PATTERNS.flatMap((pattern) =>
    Array.from(text.matchAll(pattern)).map((match) =>
      toGb(Number(match[1].replace(",", ".")), match[2])
    )
  );

const splitLine = (line: string): { label: string; value: string } | null => {
  const colon = line.indexOf(":");
  if (colon <= 0) return null;
  return {
    label: line
      .slice(0, colon)
      .replace(/[*\s]+$/, "")
      .trim()
      .toLowerCase(),
    value: line.slice(colon + 1).trim(),
  };
};

const isMemoryLabel = (label: string) =>
  /^(memory|ram|system memory)$/.test(label);

const isGraphicsLabel = (label: string) =>
  /^(graphics|graphics card|video|video card|gpu|video memory|vram)$/.test(
    label
  );

const isOsLabel = (label: string) => /^(os|operating system)$/.test(label);

export const splitGpuAlternatives = (value: string): string[] =>
  value
    // Keep a size-only note, since it can name a variant: "GTX 1060 (3GB)"
    .replace(/\(\s*(\d+(?:[.,]\d+)?\s*(?:gb|mb))\s*\)/gi, " $1")
    .replace(/\([^)]*\)/g, " ")
    .split(/\s*(?:\/|\bor\b|,|;|\|)\s*/i)
    .map((part) => part.replace(/\s+/g, " ").trim())
    .filter((part) => part.length > 1);

export const parseRequirements = (html: string): ParsedRequirements => {
  const result: ParsedRequirements = {
    ramGb: null,
    vramGb: null,
    gpuNames: [],
    is64BitOnly: false,
  };

  if (!html) return result;

  const lines = requirementsHtmlToLines(html);

  for (const line of lines) {
    if (/requires a 64-bit processor and operating system/i.test(line)) {
      result.is64BitOnly = true;
      continue;
    }

    const row = splitLine(line);
    if (!row) continue;

    if (isMemoryLabel(row.label) && result.ramGb === null) {
      const [size] = readSizes(row.value);
      if (size !== undefined && size > 0 && size <= MAX_PLAUSIBLE_RAM_GB) {
        result.ramGb = size;
      }
      continue;
    }

    if (isGraphicsLabel(row.label)) {
      const isMemoryRow = row.label === "video memory" || row.label === "vram";
      // "GTX 1060 6GB" names a model variant, not a VRAM requirement, so only
      // sizes phrased as memory count ("4GB+ of VRAM", "with 256 MB")
      const vram = (
        isMemoryRow ? readSizes(row.value) : readExplicitVram(row.value)
      ).filter(
        (size) => size >= MIN_PLAUSIBLE_VRAM_GB && size <= MAX_PLAUSIBLE_VRAM_GB
      );
      if (vram.length > 0) {
        const smallest = Math.min(...vram);
        result.vramGb =
          result.vramGb === null ? smallest : Math.min(result.vramGb, smallest);
      }

      if (!isMemoryRow) {
        result.gpuNames.push(...splitGpuAlternatives(row.value));
      }
      continue;
    }

    if (isOsLabel(row.label)) {
      const value = row.value.toLowerCase();
      const mentions64 = /64[- ]?bit|x64/.test(value);
      const mentions32 = /32[- ]?bit|x86\b/.test(value);
      if (mentions64 && !mentions32) result.is64BitOnly = true;
    }
  }

  return result;
};
