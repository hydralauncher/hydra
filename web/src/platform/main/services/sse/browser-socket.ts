/**
 * Adapts the browser WebSocket to the subset of the `ws` client API that the
 * realtime client uses. Browsers cannot send an Authorization header on a
 * WebSocket, so the token travels as a subprotocol entry; the server answers
 * with `hydra.realtime.v1` only.
 */
export const REALTIME_SUBPROTOCOL = "hydra.realtime.v1";

export interface BrowserSocketOptions {
  token: string;
  handshakeTimeout?: number;
}

export interface UnexpectedResponse {
  statusCode: number;
  headers: Record<string, string | undefined>;
  resume: () => void;
}

type Listeners = {
  open: () => void;
  message: (data: string) => void;
  ping: () => void;
  pong: () => void;
  error: (error: Error) => void;
  close: (code: number, reason: string) => void;
  "unexpected-response": (
    request: unknown,
    response: UnexpectedResponse
  ) => void;
};

export class BrowserRealtimeSocket {
  private readonly socket: WebSocket;
  private readonly listeners: { [K in keyof Listeners]: Listeners[K][] } = {
    open: [],
    message: [],
    ping: [],
    pong: [],
    error: [],
    close: [],
    "unexpected-response": [],
  };
  private opened = false;
  private handshakeTimer: ReturnType<typeof setTimeout> | null = null;

  constructor(url: string, options: BrowserSocketOptions) {
    this.socket = new WebSocket(url, [
      REALTIME_SUBPROTOCOL,
      `bearer.${options.token}`,
    ]);
    if (options.handshakeTimeout) {
      this.handshakeTimer = setTimeout(() => {
        if (!this.opened) this.terminate();
      }, options.handshakeTimeout);
    }
    this.socket.addEventListener("open", () => {
      this.opened = true;
      if (this.handshakeTimer) clearTimeout(this.handshakeTimer);
      for (const listener of this.listeners.open) listener();
    });
    this.socket.addEventListener("message", (event) => {
      if (typeof event.data !== "string") return;
      for (const listener of this.listeners.message) listener(event.data);
    });
    this.socket.addEventListener("error", () => {
      for (const listener of this.listeners.error) {
        listener(new Error("Realtime WebSocket error"));
      }
    });
    this.socket.addEventListener("close", (event) => {
      if (this.handshakeTimer) clearTimeout(this.handshakeTimer);
      // A browser hides the HTTP status of a refused handshake. Treat it as an
      // auth failure so the client mints a fresh token on the next attempt.
      if (!this.opened) {
        for (const listener of this.listeners["unexpected-response"]) {
          listener(null, { statusCode: 401, headers: {}, resume: () => {} });
        }
      }
      for (const listener of this.listeners.close) {
        listener(event.code, event.reason);
      }
    });
  }

  get readyState() {
    return this.socket.readyState;
  }

  on<K extends keyof Listeners>(event: K, listener: Listeners[K]) {
    this.listeners[event].push(listener);
    return this;
  }

  /**
   * Browsers cannot send ping frames; they answer the server's pings on their
   * own. Report a pong so the client's liveness check stays satisfied, and
   * rely on the close event to notice a dead connection.
   */
  ping() {
    for (const listener of this.listeners.pong) listener();
  }

  close(code?: number, reason?: string) {
    this.socket.close(code, reason);
  }

  terminate() {
    if (
      this.socket.readyState === WebSocket.CLOSING ||
      this.socket.readyState === WebSocket.CLOSED
    ) {
      return;
    }
    this.socket.close();
  }
}
