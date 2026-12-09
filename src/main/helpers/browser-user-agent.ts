import UserAgent from "user-agents";

const DESKTOP_BROWSER =
  /^Mozilla\/5\.0 \((?:Windows NT 10\.0; Win64; x64|Macintosh; Intel Mac OS X [\d_.]+|X11; Linux x86_64)[;)].*(?:Chrome\/\d+\.0\.0\.0 Safari\/537\.36(?: Edg\/[\d.]+)?|Firefox\/\d+\.0)$/;

const pickBrowserUserAgent = () => {
  try {
    return new UserAgent([
      DESKTOP_BROWSER,
      { deviceCategory: "desktop" },
    ]).toString();
  } catch {
    return new UserAgent({ deviceCategory: "desktop" }).toString();
  }
};

// One value per run, so an unlock and the download it starts look like the same browser.
export const browserUserAgent = pickBrowserUserAgent();
