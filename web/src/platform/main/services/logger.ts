/* eslint-disable no-console */
import { ignoresErrors, reportLoggedError } from "@renderer/services/analytics";

const prefix = "[hydra]";

export const logger = {
  log: (...args: unknown[]) => console.log(prefix, ...args),
  info: (...args: unknown[]) => console.info(prefix, ...args),
  warn: (...args: unknown[]) => console.warn(prefix, ...args),
  error: (...args: unknown[]) => {
    console.error(prefix, ...args);
    if (!ignoresErrors()) reportLoggedError(new Error().stack, args);
  },
  debug: (...args: unknown[]) => console.debug(prefix, ...args),
};
