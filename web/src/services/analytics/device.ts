/**
 * What the browser says about the PC, without asking for anything: names from
 * fixed lists and numbers. No GPU: reading its name creates a WebGL context,
 * which costs too much on a PC that draws on the CPU.
 */

const OS_PATTERNS = [
  ["Android", /Android/],
  ["iOS", /iPhone|iPad|iPod/],
  ["Windows", /Windows/],
  ["Mac OS X", /Macintosh/],
  ["Chrome OS", /CrOS/],
  ["Linux", /Linux/],
] as const;

// In this order: the later ones are also in the user agents of the first.
const BROWSER_PATTERNS = [
  ["Microsoft Edge", /Edg(?:A|iOS)?\/(\d{1,4})/],
  ["Opera", /OPR\/(\d{1,4})/],
  ["Samsung Internet", /SamsungBrowser\/(\d{1,4})/],
  ["Firefox", /(?:Firefox|FxiOS)\/(\d{1,4})/],
  ["Chrome", /(?:Chrome|CriOS)\/(\d{1,4})/],
  ["Safari", /Version\/(\d{1,4}).*Safari/],
] as const;

const readDevice = () => {
  const { userAgent, hardwareConcurrency } = navigator;
  const { deviceMemory } = navigator as { deviceMemory?: number };
  const os = OS_PATTERNS.find(([, pattern]) => pattern.test(userAgent));
  const browser = BROWSER_PATTERNS.find(([, pattern]) =>
    pattern.test(userAgent)
  );
  const version = browser && browser[1].exec(userAgent)?.[1];

  return {
    $os: os?.[0] ?? "other",
    $browser: browser?.[0] ?? "other",
    ...(version && { $browser_version: Number(version) }),
    screen_width: Math.round(screen.width * devicePixelRatio),
    screen_height: Math.round(screen.height * devicePixelRatio),
    ...(hardwareConcurrency && { cpu_threads: hardwareConcurrency }),
    // Chromium only, rounded by the browser.
    ...(deviceMemory && { memory_gb: deviceMemory }),
  };
};

let device: ReturnType<typeof readDevice> | undefined;

/** The same on every event of a visit. */
export const deviceProperties = () => (device ??= readDevice());
