import { logger } from "./main/services/logger";

type Listener = (...args: any[]) => void;

/**
 * Named channels from the platform services (`platform/main`) to the UI: the
 * services send on a channel, and the bridge's `on*` subscriptions listen on
 * it.
 */
class Ipc {
  private readonly channels = new Map<string, Set<Listener>>();
  // Other tabs of the app (the theme editor opens in its own tab).
  private readonly tabs =
    typeof BroadcastChannel === "undefined"
      ? null
      : new BroadcastChannel("hydra-ipc");

  constructor() {
    this.tabs?.addEventListener("message", (event: MessageEvent) => {
      const { channel, args } = (event.data ?? {}) as {
        channel?: unknown;
        args?: unknown;
      };
      if (typeof channel !== "string" || !Array.isArray(args)) return;
      this.send(channel, ...args);
    });
  }

  /** Sends to this tab and to every other open tab of the app. */
  broadcast(channel: string, ...args: unknown[]) {
    this.tabs?.postMessage({ channel, args });
    return this.send(channel, ...args);
  }

  on(channel: string, listener: Listener) {
    let set = this.channels.get(channel);
    if (!set) {
      set = new Set();
      this.channels.set(channel, set);
    }
    set.add(listener);
    return () => {
      set.delete(listener);
    };
  }

  /** Returns true when at least one listener received the message. */
  send(channel: string, ...args: unknown[]) {
    const set = this.channels.get(channel);
    if (!set || set.size === 0) return false;
    for (const listener of [...set]) {
      try {
        listener(...args);
      } catch (error) {
        logger.error(`Listener for "${channel}" failed`, error);
      }
    }
    return true;
  }
}

export const ipc = new Ipc();
