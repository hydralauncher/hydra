/* eslint-disable no-console */
import { ignoresErrors, reportLoggedError } from "../services/analytics";

type Level = "log" | "info" | "warn" | "error" | "debug";

// Bound now: main.tsx replaces console.log with this logger, so calling
// console.log later would call back into it forever.
const native: Record<Level, (...args: unknown[]) => void> = {
  log: console.log.bind(console),
  info: console.info.bind(console),
  warn: console.warn.bind(console),
  error: console.error.bind(console),
  debug: console.debug.bind(console),
};

const scoped = (scope: string) => {
  const write =
    (level: Level) =>
    (...args: unknown[]) =>
      native[level](`[${scope}]`, ...args);
  return {
    log: write("log"),
    info: write("info"),
    warn: write("warn"),
    error: (...args: unknown[]) => {
      native.error(`[${scope}]`, ...args);
      if (!ignoresErrors()) reportLoggedError(new Error().stack, args);
    },
    /** An error that analytics got from where it was thrown. */
    uncaught: write("error"),
    debug: write("debug"),
    verbose: write("debug"),
  };
};

const log = { scope: scoped, ...scoped("hydra") };

export default log;
