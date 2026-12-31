// The plugin's own updates (crates/hydra-decky, update.rs): downloaded while
// Steam runs, installed while the player does nothing with the plugin.

import { fetchUpdate, installUpdate, isBusy, logProblem } from "./backend";
import { nothingRuns } from "./sessions";
import { nothingShown } from "./usage";

const MINUTE_MS = 60_000;
const FIRST_LOOK_MS = MINUTE_MS;
/** How often it is seen whether a look is due and the player is idle. */
const TICK_MS = 5 * MINUTE_MS;
const LOOK_EVERY_MS = 6 * 60 * MINUTE_MS;
/** After a look that failed: the network can be away. */
const RETRY_MS = 60 * MINUTE_MS;

interface DeckyBackend {
  call(route: string, ...args: unknown[]): Promise<unknown>;
}

// The panel is asked again after the backend: it can open while that answers.
const isIdle = async () => nothingRuns() && !(await isBusy()) && nothingRuns() && nothingShown();

/**
 * Returns how long until the next look. 0: as soon as the player is idle again.
 * `mayGoOn` is asked after each wait: this copy can be retired meanwhile.
 */
async function update(mayGoOn: () => Promise<boolean>): Promise<number> {
  let answer = await fetchUpdate();
  if (answer.ok && answer.data.update === "ready") {
    // the download can take minutes
    if (!(await mayGoOn())) return 0;
    answer = await installUpdate();
    // a session began before the backend got to it
    if (answer.ok && answer.data.update === "ready") return 0;
  }
  if (!answer.ok) return RETRY_MS;
  if (answer.data.update === "installed") {
    if (!(await mayGoOn())) return 0;
    // What Decky's own "Reload" does. This copy goes, the new one takes over.
    const { DeckyBackend } = window as unknown as { DeckyBackend?: DeckyBackend };
    await DeckyBackend?.call("loader/reload_plugin", "Hydra");
  }
  return LOOK_EVERY_MS;
}

/** Keeps the plugin up to date. Returns what stops it. */
export function keepUpdated(): () => void {
  let next = 0;
  let looking = false;
  let stopped = false;
  const mayGoOn = async () => !stopped && (await isIdle()) && !stopped;
  const look = async () => {
    if (looking || Date.now() < next) return;
    looking = true;
    let wait = RETRY_MS;
    try {
      wait = (await mayGoOn()) ? await update(mayGoOn) : 0;
    } catch (error) {
      void logProblem(`update: ${String(error)}`).catch(() => undefined);
    } finally {
      next = Date.now() + wait;
      looking = false;
    }
  };
  const first = window.setTimeout(() => void look(), FIRST_LOOK_MS);
  const ticks = window.setInterval(() => void look(), TICK_MS);
  return () => {
    stopped = true;
    window.clearTimeout(first);
    window.clearInterval(ticks);
  };
}
