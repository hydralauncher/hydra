/**
 * Relative GPU performance, looked up from a table of known models.
 *
 * Scores follow 3DMark Time Spy graphics results (approximate, cross-checked
 * with gaming benchmarks) scaled so that a GTX 1060 6GB = 100. They are only
 * meant to be compared with each other. Names that are not in the table return
 * null, so callers skip the GPU check instead of guessing.
 *
 * To add a card, add one line to the matching table below.
 */

// NVIDIA desktop. "m" models (e.g. "gtx 960m") and MX/2050 are laptop-only.
const NVIDIA: Record<string, number> = {
  // Kepler / Fermi era
  "gt 710": 7,
  "gt 730": 12,
  "gt 1030": 26,
  "gtx 650": 24,
  "gtx 650 ti": 31,
  "gtx 660": 48,
  "gtx 660 ti": 55,
  "gtx 670": 62,
  "gtx 680": 69,
  "gtx 750": 36,
  "gtx 750 ti": 42,
  "gtx 760": 52,
  "gtx 770": 64,
  "gtx 780": 76,
  "gtx 780 ti": 90,
  // Maxwell
  "gtx 950": 52,
  "gtx 960": 62,
  "gtx 970": 86,
  "gtx 980": 102,
  "gtx 980 ti": 131,
  "gtx 960m": 45,
  "gtx 965m": 55,
  "gtx 970m": 71,
  "gtx 980m": 86,
  // Pascal
  "gtx 1050": 43,
  "gtx 1050 ti": 57,
  "gtx 1060 3gb": 93,
  "gtx 1060": 100,
  "gtx 1070": 143,
  "gtx 1070 ti": 160,
  "gtx 1080": 174,
  "gtx 1080 ti": 226,
  "gtx 1050 laptop": 43,
  "gtx 1050 ti laptop": 55,
  "gtx 1060 laptop": 90,
  "gtx 1070 laptop": 131,
  "gtx 1080 laptop": 162,
  // Turing GTX 16
  "gtx 1630": 45,
  "gtx 1650": 83,
  "gtx 1650 super": 114,
  "gtx 1660": 129,
  "gtx 1660 super": 143,
  "gtx 1660 ti": 148,
  "gtx 1650 laptop": 76,
  "gtx 1650 ti laptop": 86,
  "gtx 1660 ti laptop": 129,
  // Laptop MX
  "mx 110": 15,
  "mx 130": 15,
  "mx 150": 26,
  "mx 250": 29,
  "mx 330": 31,
  "mx 350": 33,
  "mx 450": 48,
  "mx 550": 60,
  "mx 570": 76,
  // RTX 20
  "rtx 2050": 83,
  "rtx 2060": 181,
  "rtx 2060 super": 207,
  "rtx 2070": 214,
  "rtx 2070 super": 238,
  "rtx 2080": 262,
  "rtx 2080 super": 281,
  "rtx 2080 ti": 338,
  "rtx 2060 laptop": 155,
  "rtx 2070 laptop": 179,
  "rtx 2070 super laptop": 190,
  "rtx 2080 laptop": 226,
  "rtx 2080 super laptop": 238,
  // RTX 30
  "rtx 3050 6gb": 114,
  "rtx 3050": 148,
  "rtx 3060": 210,
  "rtx 3060 ti": 279,
  "rtx 3070": 321,
  "rtx 3070 ti": 345,
  "rtx 3080": 421,
  "rtx 3080 ti": 464,
  "rtx 3090": 471,
  "rtx 3090 ti": 512,
  "rtx 3050 laptop": 114,
  "rtx 3050 ti laptop": 126,
  "rtx 3060 laptop": 202,
  "rtx 3070 laptop": 250,
  "rtx 3070 ti laptop": 274,
  "rtx 3080 laptop": 286,
  "rtx 3080 ti laptop": 321,
  // RTX 40
  "rtx 4060": 252,
  "rtx 4060 ti": 321,
  "rtx 4070": 424,
  "rtx 4070 super": 488,
  "rtx 4070 ti": 540,
  "rtx 4070 ti super": 571,
  "rtx 4080": 667,
  "rtx 4080 super": 679,
  "rtx 4090": 857,
  "rtx 4050 laptop": 205,
  "rtx 4060 laptop": 245,
  "rtx 4070 laptop": 281,
  "rtx 4080 laptop": 417,
  "rtx 4090 laptop": 488,
  // RTX 50
  "rtx 5060": 298,
  "rtx 5060 ti": 357,
  "rtx 5070": 536,
  "rtx 5070 ti": 655,
  "rtx 5080": 774,
  "rtx 5090": 1143,
  "rtx 5050 laptop": 226,
  "rtx 5060 laptop": 274,
  "rtx 5070 laptop": 298,
  "rtx 5070 ti laptop": 369,
  "rtx 5080 laptop": 476,
  "rtx 5090 laptop": 548,
};

// AMD. "m"/"s" suffixes are laptop chips (e.g. "rx 6600m", "rx 6700s").
const AMD: Record<string, number> = {
  // TeraScale / GCN 1
  "hd 5450": 5,
  "hd 5570": 8,
  "hd 5670": 10,
  "hd 5750": 15,
  "hd 5770": 17,
  "hd 5850": 24,
  "hd 5870": 28,
  "hd 6570": 10,
  "hd 6670": 12,
  "hd 6750": 15,
  "hd 6770": 17,
  "hd 6850": 22,
  "hd 6870": 26,
  "hd 6950": 31,
  "hd 6970": 34,
  "hd 7750": 24,
  "hd 7770": 31,
  "hd 7850": 45,
  "hd 7870": 55,
  "hd 7950": 64,
  "hd 7970": 71,
  // R7 / R9
  "r7 240": 12,
  "r7 250": 17,
  "r7 260x": 36,
  "r7 265": 45,
  "r7 360": 36,
  "r7 370": 52,
  "r9 270": 50,
  "r9 270x": 57,
  "r9 280": 64,
  "r9 280x": 71,
  "r9 285": 69,
  "r9 290": 88,
  "r9 290x": 95,
  "r9 380": 69,
  "r9 380x": 76,
  "r9 390": 98,
  "r9 390x": 105,
  "r9 fury": 119,
  "r9 fury x": 129,
  "r9 nano": 119,
  // Polaris / Vega
  "rx 460": 43,
  "rx 470": 90,
  "rx 480": 98,
  "rx 550": 31,
  "rx 560": 48,
  "rx 570": 93,
  "rx 580": 105,
  "rx 590": 117,
  "rx vega 56": 160,
  "rx vega 64": 176,
  "radeon vii": 207,
  // RDNA 1
  "rx 5500 xt": 124,
  "rx 5600 xt": 181,
  "rx 5700": 198,
  "rx 5700 xt": 217,
  "rx 5500m": 107,
  "rx 5600m": 155,
  "rx 5700m": 167,
  // RDNA 2
  "rx 6400": 83,
  "rx 6500 xt": 114,
  "rx 6600": 188,
  "rx 6600 xt": 224,
  "rx 6650 xt": 236,
  "rx 6700": 257,
  "rx 6700 xt": 286,
  "rx 6750 xt": 305,
  "rx 6800": 369,
  "rx 6800 xt": 440,
  "rx 6900 xt": 476,
  "rx 6950 xt": 512,
  "rx 6500m": 114,
  "rx 6550m": 119,
  "rx 6600m": 202,
  "rx 6650m": 214,
  "rx 6700m": 238,
  "rx 6800m": 286,
  "rx 6850m xt": 298,
  "rx 6600s": 179,
  "rx 6700s": 198,
  "rx 6800s": 214,
  // RDNA 3
  "rx 7600": 257,
  "rx 7600 xt": 262,
  "rx 7700 xt": 400,
  "rx 7800 xt": 471,
  "rx 7900 gre": 536,
  "rx 7900 xt": 631,
  "rx 7900 xtx": 702,
  "rx 7600m": 214,
  "rx 7600m xt": 238,
  "rx 7600s": 202,
  "rx 7700s": 250,
  "rx 7900m": 405,
  // RDNA 4
  "rx 9060 xt": 369,
  "rx 9070": 607,
  "rx 9070 xt": 690,
  // Integrated (Ryzen APUs, handhelds)
  "vega 3": 10,
  "vega 6": 17,
  "vega 7": 24,
  "vega 8": 23,
  "vega 10": 24,
  "vega 11": 26,
  "radeon 610m": 14,
  "radeon 660m": 43,
  "radeon 680m": 57,
  "radeon 740m": 36,
  "radeon 760m": 55,
  "radeon 780m": 67,
  "radeon 880m": 71,
  "radeon 890m": 86,
  "radeon 8050s": 190,
  "radeon 8060s": 238,
  "steam deck": 40,
};

// Intel dedicated Arc and integrated graphics
const INTEL: Record<string, number> = {
  "arc a310": 55,
  "arc a380": 85,
  "arc a580": 200,
  "arc a750": 250,
  "arc a770": 265,
  "arc b570": 260,
  "arc b580": 290,
  "arc a350m": 55,
  "arc a370m": 85,
  "arc a550m": 130,
  "arc a730m": 200,
  "arc a770m": 240,
  "arc 130v": 80,
  "arc 140v": 95,
  "arc 140t": 90,
  "arc igpu": 79,
  "iris xe max": 45,
  "iris xe": 38,
  "iris plus": 26,
  "iris pro": 14,
  iris: 12,
  "uhd 7xx": 17,
  uhd: 15,
  "uhd 6xx": 10,
  "hd 5xx": 9,
  "hd 4xxx": 7,
  "hd 4000": 5,
  "hd 2000": 3,
  hd: 5,
};

/** Laptop versions not in the table run at roughly this share of desktop */
const LAPTOP_FACTOR = 0.8;

const normalize = (name: string) =>
  name
    .toLowerCase()
    .replace(/\(r\)|\(tm\)|®|™/g, " ")
    .replace(/\b(geforce|nvidia|amd|ati|graphics|series|gpu|design)\b/g, " ")
    .replace(/\s+/g, " ")
    .trim();

const isLaptopName = (name: string) =>
  /\b(laptop|mobile|max-?q|max q)\b/.test(name);

const lookup = (table: Record<string, number>, ...keys: string[]) => {
  for (const key of keys) {
    if (table[key] !== undefined) return table[key];
  }
  return null;
};

/** Estimate for a laptop chip that has no entry of its own */
const scaleToLaptop = (desktop: number | null) =>
  desktop === null ? null : Math.round(desktop * LAPTOP_FACTOR);

/** Memory variants that are a different chip, not just more VRAM */
const nvidiaChipVariantScore = (name: string, base: string) => {
  if (base === "gtx 1060" && /\b3\s*gb\b/.test(name)) {
    return NVIDIA["gtx 1060 3gb"];
  }
  if (base === "rtx 3050" && /\b6\s*gb\b/.test(name) && !isLaptopName(name)) {
    return NVIDIA["rtx 3050 6gb"];
  }
  return null;
};

const nvidiaLaptopScore = (
  family: string,
  base: string,
  suffix: string,
  hasMobileSuffix: boolean
): number | null => {
  // Old naming: "GTX 1060M"
  if (hasMobileSuffix) {
    return (
      lookup(NVIDIA, `${base}m${suffix}`) ??
      scaleToLaptop(lookup(NVIDIA, `${base}${suffix}`))
    );
  }

  const laptop = lookup(NVIDIA, `${base}${suffix} laptop`);
  if (laptop !== null) return laptop;
  // Laptop-only chips (MX, RTX 2050) have no "laptop" key
  if (family === "mx" || base === "rtx 2050") return lookup(NVIDIA, base);
  return scaleToLaptop(lookup(NVIDIA, `${base}${suffix}`));
};

const nvidiaScore = (name: string): number | null => {
  const match =
    /\b(rtx|gtx|gt|mx)\s*(\d{3,4})(m)?\b\s*(ti\s*super|ti|super)?/.exec(name);
  if (!match) return null;

  const [, family, model, mobileSuffix, variant] = match;
  const suffix = variant ? ` ${variant.replace(/\s+/g, " ")}` : "";
  const base = `${family} ${model}`;

  const chipVariant = nvidiaChipVariantScore(name, base);
  if (chipVariant !== null) return chipVariant;

  if (mobileSuffix || isLaptopName(name)) {
    return nvidiaLaptopScore(family, base, suffix, Boolean(mobileSuffix));
  }

  return lookup(NVIDIA, `${base}${suffix}`, base);
};

/** Steam Deck LCD / OLED ("gpu" is stripped by normalize) */
const STEAM_DECK_PATTERN =
  /\bcustom\s*(?:gpu\s*)?0(405|932)\b|\b(van gogh|sephiroth|aerith)\b/;

/** RX 580, RX 6700 XT, RX 6600M, RX 7600M XT, RX 6700S */
const amdRxScore = ([, model, mobile, variant]: RegExpExecArray) => {
  const suffix = variant ? ` ${variant}` : "";
  const desktop = () => lookup(AMD, `rx ${model}${suffix}`, `rx ${model}`);
  if (!mobile) return desktop();

  return (
    lookup(AMD, `rx ${model}${mobile}${suffix}`, `rx ${model}${mobile}`) ??
    scaleToLaptop(desktop())
  );
};

/** GCN-era names: R9 Fury, R9 290X, R7 370, HD 7970 */
const amdLegacyScore = (name: string): number | null => {
  const fury = /\br9\s*(fury\s*x|fury|nano)\b/.exec(name);
  if (fury) return lookup(AMD, `r9 ${fury[1].replace(/\s+/g, " ")}`);

  const r = /\br([79])\s*(\d{3})\s*(x)?\b/.exec(name);
  if (r) {
    return lookup(AMD, `r${r[1]} ${r[2]}${r[3] ?? ""}`, `r${r[1]} ${r[2]}`);
  }

  const hd = /\bhd\s*(\d{4})\b/.exec(name);
  return hd ? lookup(AMD, `hd ${hd[1]}`) : null;
};

const amdScore = (name: string): number | null => {
  if (STEAM_DECK_PATTERN.test(name)) return AMD["steam deck"];
  if (/\bradeon\s*vii\b/.test(name)) return AMD["radeon vii"];

  const vegaDedicated = /\b(?:rx\s*)?vega\s*(56|64)\b/.exec(name);
  if (vegaDedicated) return AMD[`rx vega ${vegaDedicated[1]}`];

  const vegaIntegrated = /\bvega\s*(\d{1,2})\b/.exec(name);
  if (vegaIntegrated) return lookup(AMD, `vega ${vegaIntegrated[1]}`);

  const rx = /\brx\s*(\d{3,4})\s*([ms])?\b\s*(xtx|xt|gre)?/.exec(name);
  if (rx) return amdRxScore(rx);

  // Integrated RDNA: "Radeon 780M", "Radeon 8060S"
  const igpu = /\bradeon\s*(\d{3,4})([ms])\b/.exec(name);
  if (igpu) return lookup(AMD, `radeon ${igpu[1]}${igpu[2]}`);

  return amdLegacyScore(name);
};

const intelIrisScore = (name: string): number | null => {
  if (!/\biris\b/.test(name)) return null;
  if (/\biris\s*xe\s*max\b/.test(name)) return INTEL["iris xe max"];
  if (/\biris\s*xe\b/.test(name)) return INTEL["iris xe"];
  if (/\biris\s*plus\b/.test(name)) return INTEL["iris plus"];
  if (/\biris\s*pro\b/.test(name)) return INTEL["iris pro"];
  return INTEL.iris;
};

const intelUhdScore = (model: string | undefined) => {
  if (!model) return INTEL.uhd;
  return model.startsWith("7") ? INTEL["uhd 7xx"] : INTEL["uhd 6xx"];
};

const intelHdScore = (model: number) => {
  if (model >= 4200) return INTEL["hd 4xxx"];
  if (model >= 4000) return INTEL["hd 4000"];
  if (model >= 2000) return INTEL["hd 2000"];
  if (model >= 500) return INTEL["hd 5xx"];
  return INTEL.hd;
};

const intelScore = (name: string): number | null => {
  const arc = /\barc\s*([ab])\s*(\d{3})(m)?\b/.exec(name);
  if (arc) return lookup(INTEL, `arc ${arc[1]}${arc[2]}${arc[3] ?? ""}`);

  const lunar = /\barc\s*(1[34]0[vt])\b/.exec(name);
  if (lunar) return lookup(INTEL, `arc ${lunar[1]}`);

  // Meteor Lake and newer iGPUs report as plain "Intel Arc Graphics"
  if (/\barc\b/.test(name)) return INTEL["arc igpu"];

  const iris = intelIrisScore(name);
  if (iris !== null) return iris;

  const uhd = /\buhd\s*(\d{3})?\b/.exec(name);
  if (uhd) return intelUhdScore(uhd[1]);

  const hd = /\bhd\s*(\d{3,4})?\b/.exec(name);
  return hd ? intelHdScore(Number(hd[1] ?? 0)) : null;
};

/**
 * Cleans the GL renderer string Electron reports on Linux and macOS, e.g.
 * "NVIDIA GeForce GTX 1060 6GB/PCIe/SSE2", "Mesa Intel(R) UHD Graphics 620
 * (KBL GT2)" or "ANGLE (NVIDIA, NVIDIA GeForce RTX 3060 Direct3D11 ...)".
 */
/**
 * "ANGLE (Vendor, Device Direct3D11 vs_5_0 ps_5_0, D3D11)" -> "Device". Split
 * on commas instead of a regex, so long renderer strings cannot backtrack.
 */
const parseAngleRenderer = (renderer: string): string | null => {
  if (!/^ANGLE \(/i.test(renderer) || !renderer.endsWith(")")) return null;

  const [, device] = renderer.slice("ANGLE (".length, -1).split(",");
  if (!device?.trim()) return null;

  const direct3d = device.search(/ Direct3D/i);
  return (direct3d >= 0 ? device.slice(0, direct3d) : device)
    .trim()
    .replace(/^ANGLE Metal Renderer: ?/i, "");
};

export const cleanGpuRendererName = (renderer: string): string => {
  const trimmed = renderer.trim();
  const name = parseAngleRenderer(trimmed) ?? trimmed;

  return name
    .replace(/\/(PCIe|SSE2|AGP|PCI)\b.*$/i, "")
    .replace(/^Mesa\s+/i, "")
    .replace(
      /\((?:[A-Z]{2,4} ?GT\d|LLVM[^)]{0,80}|radeonsi[^)]{0,80}|DRM[^)]{0,80})\)/gi,
      " "
    )
    .replace(/\s+/g, " ")
    .trim();
};

/**
 * Integrated GPUs share system RAM; the "VRAM" they report is only a reserved
 * slice, so it says nothing about what the GPU can use.
 */
export const isIntegratedGpu = (rawName: string): boolean => {
  const name = normalize(rawName);
  if (/\barc\s*[ab]\s*\d{3}/.test(name)) return false;
  if (/\b(?:rx\s*)?vega\s*(56|64)\b|\bradeon\s*vii\b/.test(name)) return false;

  return (
    /\b(uhd|iris|arc|apple|adreno)\b/.test(name) ||
    (/\bintel\b/.test(name) && /\bhd\b/.test(name)) ||
    /\bvega\s*\d{1,2}\b/.test(name) ||
    /\bradeon\s*\d{3,4}[ms]\b/.test(name) ||
    /^radeon$/.test(name) ||
    STEAM_DECK_PATTERN.test(name)
  );
};

export const getGpuScore = (rawName: string): number | null => {
  if (!rawName) return null;
  const name = normalize(rawName);

  // "Intel HD Graphics 4000" would otherwise look like an AMD "HD 4000"
  if (/\bintel\b/.test(name) || /\b(arc|iris|uhd)\b/.test(name)) {
    return intelScore(name);
  }

  if (/\b(rtx|gtx|gt|mx)\s*\d/.test(name)) return nvidiaScore(name);

  return amdScore(name);
};
