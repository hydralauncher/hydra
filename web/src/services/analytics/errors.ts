/** A place in the app's own code. */
export interface Place {
  file: string;
  line: number;
  column: number;
}

export type ErrorKind =
  "UncaughtError" | "UnhandledRejection" | "RenderError" | "LoggedError";

const MAX_PLACES = 20;

// The end of a stack line: "(https://host/assets/index.js:1:234)" in Chrome,
// "name@https://host/assets/index.js:1:234" in Firefox and Safari.
const STACK_LINE = /(https?:\/\/[^\s()@]+):(\d+):(\d+)\)?$/;
// The build's files and the dev server's. Page addresses, which hold ids, and
// browser extensions are neither.
const OWN_FILE = /^\/((?:assets|src)\/.+\.(?:js|jsx|ts|tsx))$/;

const placeAt = (url: string, line: number, column: number): Place | null => {
  try {
    const { origin, pathname } = new URL(url);
    const file = OWN_FILE.exec(pathname)?.[1];
    if (origin !== location.origin || !file) return null;
    return { file, line, column };
  } catch {
    return null;
  }
};

/** The app's own places in a stack, innermost first. */
export const placesInStack = (stack: unknown): Place[] => {
  if (typeof stack !== "string") return [];
  const places: Place[] = [];
  for (const text of stack.split("\n")) {
    const match = STACK_LINE.exec(text.trim());
    const place = match && placeAt(match[1], +match[2], +match[3]);
    if (place) places.push(place);
    if (places.length === MAX_PLACES) break;
  }
  return places;
};

export const placesOfError = (error: unknown): Place[] =>
  error instanceof Error ? placesInStack(error.stack) : [];

export const placesOfErrorEvent = (event: ErrorEvent): Place[] => {
  const places = placesOfError(event.error);
  if (places.length > 0) return places;
  const place = placeAt(event.filename, event.lineno, event.colno);
  return place ? [place] : [];
};

export const placeName = ({ file, line, column }: Place) =>
  `${file}:${line}:${column}`;

/**
 * A `$exception` event's properties: where it happened and the error's code
 * (`error-code.ts`), never its text.
 */
export const exceptionProperties = (
  kind: ErrorKind,
  places: Place[],
  code: string | null
) => ({
  ...(code ? { error_code: code } : {}),
  $exception_list: [
    {
      type: kind,
      value: placeName(places[0]),
      mechanism: {
        type: "generic",
        handled: kind === "LoggedError",
        synthetic: false,
      },
      stacktrace: {
        type: "raw",
        // PostHog lists the innermost frame last.
        frames: [...places].reverse().map(({ file, line, column }) => ({
          platform: "custom",
          lang: "javascript",
          function: "?",
          filename: file,
          lineno: line,
          colno: column,
          in_app: true,
          resolved: true,
        })),
      },
    },
  ],
  $exception_fingerprint: placeName(places[0]),
});
