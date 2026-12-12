import { HydraApiError } from "@renderer/platform/hydra-api";
import { SubscriptionRequiredError, UserNotLoggedInError } from "@shared";

/**
 * An error's code: what kind of failure it was. Only codes of the fixed shapes
 * below come out, never the error's text (it can hold links and names). The desktop app
 * reads the same codes (crates/hydra-analytics/src/code.rs).
 */

// Words in the text (lowercased) and the code they mean, first match wins.
const KINDS: [string, string[]][] = [
  [
    "timeout",
    [
      "timed out",
      "timeout",
      "econnaborted",
      "etimedout",
      "deadline has elapsed",
    ],
  ],
  [
    "dns",
    [
      "dns error",
      "failed to lookup address",
      "no such host",
      "name or service not known",
      "getaddrinfo",
      "enotfound",
    ],
  ],
  ["tls", ["certificate", "tls handshake", "ssl", "invalidcertificate"]],
  [
    "connection_lost",
    [
      "connection reset",
      "broken pipe",
      "connection closed",
      "connection aborted",
      "unexpected eof",
      "econnreset",
      "socket closed",
    ],
  ],
  [
    "network",
    [
      "err_network",
      "error sending request",
      "error trying to connect",
      "connection refused",
      "econnrefused",
      "network is unreachable",
      "network error",
      "networkerror",
      "failed to fetch",
    ],
  ],
  [
    "permission_denied",
    ["permission denied", "access is denied", "eacces", "eperm"],
  ],
  ["disk_full", ["no space left", "not enough space", "disk full", "enospc"]],
  [
    "file_not_found",
    [
      "no such file",
      "cannot find the file",
      "cannot find the path",
      "enoent",
      "file not found",
    ],
  ],
  ["not_logged_in", ["user not logged in", "usernotloggedin", "not signed in"]],
  [
    "subscription_required",
    [
      "active-subscription-required",
      "subscriptionrequired",
      "subscription required",
    ],
  ],
];

// `Request failed with status code 404` and the like.
const STATUS =
  /(?:status code |status client error \(|status server error \(|status: |status |http )(\d{3})(?!\d)/;

const httpCode = (status: unknown) =>
  typeof status === "number" &&
  Number.isInteger(status) &&
  status >= 100 &&
  status <= 599
    ? `http_${status}`
    : null;

const codeOfText = (text: string): string | null => {
  const lower = text.toLowerCase();
  const status = STATUS.exec(lower);
  const http = status ? httpCode(Number(status[1])) : null;
  if (http) return http;
  return (
    KINDS.find(([, words]) => words.some((w) => lower.includes(w)))?.[0] ?? null
  );
};

const codeOfValue = (value: unknown): string | null => {
  if (value instanceof UserNotLoggedInError) return "not_logged_in";
  if (value instanceof SubscriptionRequiredError)
    return "subscription_required";
  if (value instanceof HydraApiError) {
    return (
      httpCode(value.status) ??
      (value.code ? codeOfText(value.code) : null) ??
      codeOfText(value.message)
    );
  }
  if (value instanceof Error) {
    const status = (value as { status?: unknown }).status;
    return httpCode(status) ?? codeOfText(`${value.name} ${value.message}`);
  }
  if (typeof value === "string") return codeOfText(value);
  return null;
};

const CONNECTIVITY = ["timeout", "dns", "tls", "connection_lost", "network"];

/** No answer from the other side: offline, DNS, TLS, a timeout or a dropped connection. */
export const isConnectivity = (code: string) => CONNECTIVITY.includes(code);

/** The first code among what was logged or thrown. */
export const errorCode = (values: unknown[]): string | null => {
  for (const value of values) {
    const code = codeOfValue(value);
    if (code) return code;
  }
  return null;
};
