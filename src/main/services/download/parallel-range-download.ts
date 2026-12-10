import fs from "node:fs";
import { setTimeout as sleep } from "node:timers/promises";
import {
  isRetryableHttpStatus,
  parseRetryAfterMs,
} from "./js-http-downloader-helpers.js";
import {
  markSavedRange,
  missingRanges,
  rangeResourceId,
  readRangeState,
  removeRangeState,
  saveRangeState,
  type RangeDownloadState,
} from "./range-download-state.js";

const PARALLEL_RANGE_FAILURE_LIMIT = 2;
const MAX_PARALLEL_CONNECTIONS = 16;
const RANGE_CHECKPOINT_INTERVAL_MS = 1000;
const STRONG_LAST_MODIFIED_AGE_MS = 60_000;

export const PARALLEL_RANGE_SIZE = 8 * 1024 * 1024;
export const PARALLEL_RANGE_COUNT = 4;
export const MAX_PARALLEL_RANGE_SIZE = 256 * 1024 * 1024;

export function getRangeSizeForRequestBudget(
  totalBytes: number,
  maxRanges: number
): number {
  if (!Number.isSafeInteger(totalBytes) || totalBytes <= 0) {
    return PARALLEL_RANGE_SIZE;
  }
  const units = Math.ceil(totalBytes / (maxRanges * PARALLEL_RANGE_SIZE));
  return Math.min(
    MAX_PARALLEL_RANGE_SIZE,
    Math.max(PARALLEL_RANGE_SIZE, units * PARALLEL_RANGE_SIZE)
  );
}

// Ranges a download should need at most when the caller sets no size. Hosts
// rate-limit by request count, so a large file gets larger ranges.
const DEFAULT_RANGE_REQUEST_BUDGET = 1024;

export function getDefaultParallelRangeSize(totalBytes: number): number {
  return getRangeSizeForRequestBudget(totalBytes, DEFAULT_RANGE_REQUEST_BUDGET);
}

// Times one range is retried after a retryable HTTP status before the whole
// download gives up and falls back to the downloader's own retry.
export const RANGE_STATUS_RETRY_LIMIT = 4;
const RANGE_RETRY_AFTER_CAP_MS = 20_000;
const RANGE_RETRY_BASE_DELAY_MS = 1000;
const RANGE_RETRY_MAX_DELAY_MS = 15_000;
// After the server pushes back, connections come back one per quiet window.
export const CONNECTION_RECOVERY_MS = 60_000;

function getRangeRetryDelayMs(
  error: ParallelRangeHttpStatusError,
  attempt: number
): number {
  const retryAfter = parseRetryAfterMs(error.retryAfter, Date.now());
  if (retryAfter !== null)
    return Math.min(retryAfter, RANGE_RETRY_AFTER_CAP_MS);
  return Math.min(
    RANGE_RETRY_BASE_DELAY_MS * 2 ** (attempt - 1),
    RANGE_RETRY_MAX_DELAY_MS
  );
}

/** Caps how many range requests run at once, and lowers the cap under load. */
export class RangeConnectionLimit {
  private active = 0;
  private limit: number;
  private changedAt = -Infinity;
  private readonly waiters = new Set<() => void>();

  constructor(
    private readonly max: number,
    private readonly now: () => number = Date.now
  ) {
    this.limit = max;
  }

  get current(): number {
    return this.limit;
  }

  /** Halve the connections after the server says it is overloaded. */
  reduce(): void {
    this.limit = Math.max(1, Math.ceil(this.limit / 2));
    this.changedAt = this.now();
  }

  async acquire(signal: AbortSignal): Promise<void> {
    for (;;) {
      signal.throwIfAborted();
      if (
        this.limit < this.max &&
        this.now() - this.changedAt >= CONNECTION_RECOVERY_MS
      ) {
        this.limit++;
        this.changedAt = this.now();
      }
      if (this.active < this.limit) {
        this.active++;
        return;
      }
      await new Promise<void>((resolve, reject) => {
        const onAbort = () => {
          this.waiters.delete(wake);
          reject(signal.reason);
        };
        const wake = () => {
          signal.removeEventListener("abort", onAbort);
          resolve();
        };
        this.waiters.add(wake);
        signal.addEventListener("abort", onAbort, { once: true });
      });
    }
  }

  release(): void {
    this.active--;
    const waiters = [...this.waiters];
    this.waiters.clear();
    for (const wake of waiters) wake();
  }
}

export class ParallelRangeUnsupportedError extends Error {
  readonly retryable = true;
}

export class ParallelRangeHttpStatusError extends Error {
  constructor(
    readonly statusCode: number,
    readonly retryAfter: string | null
  ) {
    super(`Byte range server returned HTTP ${statusCode}`);
  }
}

export function shouldDowngradeParallelRanges(
  error: unknown,
  failureCount: number
): boolean {
  return (
    error instanceof ParallelRangeUnsupportedError ||
    failureCount >= PARALLEL_RANGE_FAILURE_LIMIT
  );
}

export function getRangeTotal(
  response: Response,
  start: number,
  end: number
): number | null {
  if (response.status !== 206) return null;
  const match = /^bytes (\d+)-(\d+)\/(\d+)$/i.exec(
    response.headers.get("content-range") ?? ""
  );
  if (!match) return null;

  const [, actualStart, actualEnd, totalValue] = match;
  const total = Number(totalValue);
  const encoding = response.headers.get("content-encoding")?.toLowerCase();
  if (
    Number(actualStart) !== start ||
    Number(actualEnd) !== Math.min(end, total - 1) ||
    !Number.isSafeInteger(total) ||
    total <= start ||
    (encoding && encoding !== "identity")
  ) {
    return null;
  }

  const length = response.headers.get("content-length");
  if (length && Number(length) !== Number(actualEnd) - start + 1) {
    return null;
  }
  return total;
}

export function getStrongRangeValidator(response: Response): string | null {
  const etag = response.headers.get("etag");
  if (etag !== null) {
    return /^"[\x21\x23-\x7e\x80-\xff]*"$/.test(etag) ? etag : null;
  }
  const modified = response.headers.get("last-modified");
  const date = response.headers.get("date");
  // RFC 9110 8.8.2.2 permits a date validator when the clocks are far enough
  // apart. Keep the conservative 60-second margin used by older HTTP specs.
  return modified &&
    date &&
    Number.isFinite(Date.parse(modified)) &&
    Number.isFinite(Date.parse(date)) &&
    Date.parse(date) - Date.parse(modified) >= STRONG_LAST_MODIFIED_AGE_MS
    ? modified
    : null;
}

export function getRangeResumeCapability(
  response: Response,
  requestedRange: string | undefined,
  ifRange?: string
): "unknown" | "supported" | "unsupported" {
  const range = /^bytes=(\d+)-(\d*)$/.exec(requestedRange ?? "");
  if (!range) return "unknown";
  if (
    /^(text\/html|application\/xhtml)/i.test(
      response.headers.get("content-type") ?? ""
    )
  ) {
    return "unknown";
  }
  // A changed If-Range validator legitimately returns the entire resource.
  if (response.status === 200) return ifRange ? "unknown" : "unsupported";
  const start = Number(range[1]);
  const end = range[2] ? Number(range[2]) : Number.MAX_SAFE_INTEGER;
  return getRangeTotal(response, start, end) !== null ? "supported" : "unknown";
}

export interface ParallelRangeDownloadOptions {
  url: string;
  headers: Record<string, string>;
  firstResponse: Response;
  filePath: string;
  startByte: number;
  total: number;
  rangeSize?: number;
  connectionCount?: number;
  maxRanges?: number;
  resourceId?: string;
  signal: AbortSignal;
  abort: () => void;
  beforeChunk: (length: number) => Promise<void>;
  beforeComplete?: () => Promise<void>;
  afterChunk: (length: number) => void;
  onReadPending: (offset: number, pending: boolean) => void;
  /** A range got a retryable status and waits before asking again. */
  onRangeRetry?: (retry: {
    statusCode: number;
    attempt: number;
    delayMs: number;
    connections: number;
  }) => void;
}

// The byte range a 206 response says it carries.
function getResponseRange(response: Response): ByteRange | null {
  if (response.status !== 206) return null;
  const match = /^bytes (\d+)-(\d+)\//i.exec(
    response.headers.get("content-range") ?? ""
  );
  return match ? { start: Number(match[1]), end: Number(match[2]) } : null;
}

interface ByteRange {
  start: number;
  end: number;
}

export async function downloadParallelRanges({
  url,
  headers,
  firstResponse,
  filePath,
  startByte,
  total,
  rangeSize = PARALLEL_RANGE_SIZE,
  connectionCount = PARALLEL_RANGE_COUNT,
  maxRanges = Infinity,
  resourceId,
  signal,
  abort,
  beforeChunk,
  beforeComplete,
  afterChunk,
  onReadPending,
  onRangeRetry,
}: ParallelRangeDownloadOptions): Promise<boolean> {
  const validator = getStrongRangeValidator(firstResponse);
  if (!validator) {
    await firstResponse.body?.cancel();
    throw new ParallelRangeUnsupportedError(
      "The download server did not provide a byte-range validator"
    );
  }
  const saved = readRangeState(filePath);
  if (
    saved &&
    (saved.total !== total ||
      saved.validator !== validator ||
      saved.resourceId !== rangeResourceId(resourceId))
  ) {
    await firstResponse.body?.cancel();
    throw new Error(
      "The download resource changed. Keeping the saved partial file."
    );
  }
  if (
    !Number.isSafeInteger(rangeSize) ||
    rangeSize <= 0 ||
    !Number.isSafeInteger(connectionCount) ||
    connectionCount < 1 ||
    connectionCount > MAX_PARALLEL_CONNECTIONS ||
    !(
      maxRanges === Infinity ||
      (Number.isSafeInteger(maxRanges) && maxRanges > 0)
    )
  ) {
    await firstResponse.body?.cancel();
    throw new Error("Invalid parallel download limits");
  }
  const state: RangeDownloadState = saved ?? {
    version: 1,
    total,
    validator,
    resourceId: rangeResourceId(resourceId),
    ranges: startByte > 0 ? [[0, startByte]] : [],
  };
  // The probe was requested before the total was known, so it can be smaller
  // than rangeSize. Make it the first job so its response is not wasted.
  const probe = getResponseRange(firstResponse);
  const jobs: ByteRange[] = [];
  for (const [start, end] of missingRanges(state)) {
    for (let offset = start; offset < end && jobs.length < maxRanges; ) {
      const adoptProbe =
        jobs.length === 0 &&
        probe?.start === offset &&
        probe.end < end &&
        probe.end - probe.start < rangeSize;
      const next = adoptProbe
        ? probe.end + 1
        : Math.min(offset + rangeSize, end);
      jobs.push({ start: offset, end: next - 1 });
      offset = next;
    }
    if (jobs.length >= maxRanges) break;
  }
  const file = await fs.promises.open(filePath, "r+");
  let lastCheckpoint = Date.now();
  let checkpoint: Promise<void> = Promise.resolve();
  const persist = (): Promise<void> => {
    // Snapshot before sync so the map never claims bytes that sync did not see.
    const snapshot = {
      ...state,
      ranges: state.ranges.map(([start, end]): [number, number] => [
        start,
        end,
      ]),
    };
    checkpoint = checkpoint.then(async () => {
      await file.sync();
      await saveRangeState(filePath, snapshot);
    });
    return checkpoint;
  };
  let nextJob = 0;
  let firstUsed = false;
  const runRange = async (range: ByteRange): Promise<void> => {
    signal.throwIfAborted();
    let response: Response;
    const probeTotal = getRangeTotal(firstResponse, range.start, range.end);
    if (!firstUsed && probeTotal === total) {
      firstUsed = true;
      response = firstResponse;
    } else {
      onReadPending(range.start, true);
      try {
        response = await fetch(url, {
          headers: {
            ...headers,
            Range: `bytes=${range.start}-${range.end}`,
            "If-Range": validator,
          },
          signal,
        });
      } finally {
        onReadPending(range.start, false);
      }
    }
    if (
      getRangeTotal(response, range.start, range.end) !== total ||
      getStrongRangeValidator(response) !== validator
    ) {
      await response.body?.cancel();
      if (response.status >= 400) {
        throw new ParallelRangeHttpStatusError(
          response.status,
          response.headers.get("retry-after")
        );
      }
      throw new ParallelRangeUnsupportedError(
        "The download server stopped serving matching byte ranges"
      );
    }
    if (!response.body) throw new Error("Range response body is null");
    const reader = response.body.getReader();
    let received = 0;
    const writeChunk = async (
      chunk: Uint8Array,
      written = 0
    ): Promise<void> => {
      if (written === chunk.length) return;
      const offset = range.start + received;
      const result = await file.write(
        chunk,
        written,
        chunk.length - written,
        offset
      );
      if (!result.bytesWritten)
        throw new Error("Could not write the downloaded byte range");
      markSavedRange(state, offset, offset + result.bytesWritten);
      received += result.bytesWritten;
      afterChunk(result.bytesWritten);
      return writeChunk(chunk, written + result.bytesWritten);
    };
    try {
      const chunks: AsyncIterable<Uint8Array> = {
        [Symbol.asyncIterator]: () => ({
          next: async () => {
            onReadPending(range.start, true);
            try {
              return await reader.read();
            } finally {
              onReadPending(range.start, false);
            }
          },
        }),
      };
      for await (const chunk of chunks) {
        if (received + chunk.length > range.end - range.start + 1) {
          throw new ParallelRangeUnsupportedError(
            "The server sent more data than the requested byte range"
          );
        }
        await beforeChunk(chunk.length);
        signal.throwIfAborted();
        await writeChunk(chunk);
        if (Date.now() - lastCheckpoint >= RANGE_CHECKPOINT_INTERVAL_MS) {
          lastCheckpoint = Date.now();
          await persist();
        }
        signal.throwIfAborted();
      }
    } finally {
      await reader.cancel().catch(() => undefined);
      reader.releaseLock();
    }
    if (received !== range.end - range.start + 1) {
      const error = new Error(
        "Byte range ended before its expected size"
      ) as Error & { retryable: boolean };
      error.retryable = true;
      throw error;
    }
  };
  const connections = new RangeConnectionLimit(connectionCount);
  // A retryable status pauses only the range that got it: that range waits
  // and asks again while the other connections keep downloading.
  const runRangeWithRetry = async (range: ByteRange): Promise<void> => {
    for (let attempt = 1; ; attempt++) {
      let delayMs: number;
      await connections.acquire(signal);
      try {
        await runRange(range);
        return;
      } catch (error) {
        if (
          !(error instanceof ParallelRangeHttpStatusError) ||
          !isRetryableHttpStatus(error.statusCode) ||
          attempt > RANGE_STATUS_RETRY_LIMIT
        ) {
          throw error;
        }
        connections.reduce();
        delayMs = getRangeRetryDelayMs(error, attempt);
        onRangeRetry?.({
          statusCode: error.statusCode,
          attempt,
          delayMs,
          connections: connections.current,
        });
      } finally {
        connections.release();
      }
      await sleep(delayMs, undefined, { signal });
    }
  };
  const worker = async (): Promise<void> => {
    for (let job = jobs[nextJob++]; job; job = jobs[nextJob++]) {
      await runRangeWithRetry(job);
    }
  };
  let workers: Promise<void>[] = [];
  try {
    await persist();
    workers = Array.from(
      { length: Math.min(connectionCount, jobs.length) },
      () => worker()
    );
    try {
      await Promise.all(workers);
    } catch (error) {
      abort();
      await Promise.allSettled(workers);
      throw error;
    }
    return missingRanges(state).length === 0;
  } finally {
    try {
      await persist();
    } finally {
      await file.close();
      if (!firstUsed) await firstResponse.body?.cancel().catch(() => undefined);
    }
    if (missingRanges(state).length === 0) {
      await beforeComplete?.();
      removeRangeState(filePath);
    }
  }
}
