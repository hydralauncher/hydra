import assert from "node:assert/strict";
import fs from "node:fs";
import http from "node:http";
import type { AddressInfo } from "node:net";
import os from "node:os";
import path from "node:path";
import { describe, it, type TestContext } from "node:test";

import {
  CONNECTION_RECOVERY_MS,
  ParallelRangeHttpStatusError,
  RANGE_STATUS_RETRY_LIMIT,
  RangeConnectionLimit,
  downloadParallelRanges,
  getDefaultParallelRangeSize,
} from "./parallel-range-download.ts";
import { configureRangeStateDirectory } from "./range-download-state.ts";

const MiB = 1024 * 1024;
const RANGE = 8 * 1024;
const ETAG = '"v1"';

type Reply = "ok" | { status: number; retryAfter?: string };

interface RangeRequest {
  start: number;
  end: number;
  startedAt: number;
  inFlight: number;
}

// Serves `content` as byte ranges. `reply` can answer a request with an error.
async function startRangeServer(
  t: TestContext,
  content: Buffer,
  reply: (start: number, attempt: number) => Reply = () => "ok",
  delayMs = 0
) {
  const requests: RangeRequest[] = [];
  const attempts = new Map<number, number>();
  let inFlight = 0;
  const server = http.createServer((req, res) => {
    const match = /^bytes=(\d+)-(\d+)$/.exec(req.headers.range ?? "");
    assert.ok(match, `unexpected Range header ${req.headers.range}`);
    const start = Number(match[1]);
    const end = Math.min(Number(match[2]), content.length - 1);
    const attempt = (attempts.get(start) ?? 0) + 1;
    attempts.set(start, attempt);
    inFlight++;
    requests.push({ start, end, startedAt: Date.now(), inFlight });
    setTimeout(() => {
      const answer = reply(start, attempt);
      if (answer !== "ok") {
        const headers: Record<string, string> = { ETag: ETAG };
        if (answer.retryAfter !== undefined)
          headers["Retry-After"] = answer.retryAfter;
        res.writeHead(answer.status, headers).end();
      } else {
        res
          .writeHead(206, {
            ETag: ETAG,
            "Accept-Ranges": "bytes",
            "Content-Range": `bytes ${start}-${end}/${content.length}`,
            "Content-Length": String(end - start + 1),
          })
          .end(content.subarray(start, end + 1));
      }
      res.on("close", () => inFlight--);
    }, delayMs);
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  t.after(() => new Promise<void>((resolve) => server.close(() => resolve())));
  const { port } = server.address() as AddressInfo;
  return { url: `http://127.0.0.1:${port}/file.bin`, requests };
}

function setup(t: TestContext, size: number) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "parallel-ranges-"));
  t.after(() => fs.promises.rm(root, { recursive: true, force: true }));
  configureRangeStateDirectory(path.join(root, "state"));
  fs.mkdirSync(path.join(root, "state"));
  const filePath = path.join(root, "file.bin");
  fs.writeFileSync(filePath, "");
  const content = Buffer.alloc(size);
  for (let i = 0; i < size; i++) content[i] = (i * 31 + 7) % 251;
  return { filePath, content };
}

async function download(
  url: string,
  filePath: string,
  total: number,
  options: { rangeSize?: number; connectionCount?: number } = {}
) {
  const rangeSize = options.rangeSize ?? RANGE;
  const controller = new AbortController();
  let abortCalls = 0;
  const firstResponse = await fetch(url, {
    headers: { Range: `bytes=0-${RANGE - 1}` },
  });
  const complete = await downloadParallelRanges({
    url,
    headers: {},
    firstResponse,
    filePath,
    startByte: 0,
    total,
    rangeSize,
    connectionCount: options.connectionCount ?? 4,
    signal: controller.signal,
    abort: () => {
      abortCalls++;
      controller.abort();
    },
    beforeChunk: async () => undefined,
    afterChunk: () => undefined,
    onReadPending: () => undefined,
  });
  return { complete, abortCalls };
}

describe("downloadParallelRanges", () => {
  it("keeps healthy connections running when one range gets HTTP 503", async (t) => {
    const { filePath, content } = setup(t, RANGE * 8);
    const failing = RANGE * 3;
    const { url } = await startRangeServer(t, content, (start, attempt) =>
      start === failing && attempt === 1
        ? { status: 503, retryAfter: "0" }
        : "ok"
    );

    const { complete, abortCalls } = await download(
      url,
      filePath,
      content.length
    );

    assert.equal(complete, true);
    assert.equal(abortCalls, 0);
    assert.deepEqual(fs.readFileSync(filePath), content);
  });

  it("opens fewer connections after a range gets HTTP 503", async (t) => {
    const { filePath, content } = setup(t, RANGE * 16);
    let throttledAt = Infinity;
    const { url, requests } = await startRangeServer(
      t,
      content,
      (start, attempt) => {
        // Late enough that every connection is already open.
        if (start === RANGE * 6 && attempt === 1) {
          throttledAt = Date.now();
          return { status: 503, retryAfter: "0" };
        }
        return "ok";
      },
      20
    );

    await download(url, filePath, content.length);

    const before = requests.filter((r) => r.startedAt < throttledAt);
    const after = requests.filter((r) => r.startedAt > throttledAt);
    assert.ok(Math.max(...before.map((r) => r.inFlight)) >= 3);
    assert.ok(after.length > 0);
    assert.ok(
      Math.max(...after.map((r) => r.inFlight)) <= 2,
      `in flight after 503: ${after.map((r) => r.inFlight)}`
    );
  });

  it("gives up on a range that keeps getting HTTP 503", async (t) => {
    const { filePath, content } = setup(t, RANGE * 4);
    const failing = RANGE * 2;
    const { url, requests } = await startRangeServer(t, content, (start) =>
      start === failing ? { status: 503, retryAfter: "0" } : "ok"
    );

    await assert.rejects(
      download(url, filePath, content.length),
      (error: unknown) =>
        error instanceof ParallelRangeHttpStatusError &&
        error.statusCode === 503
    );
    assert.equal(
      requests.filter((r) => r.start === failing).length,
      RANGE_STATUS_RETRY_LIMIT + 1
    );
  });

  it("still fails at once on a status that is not retryable", async (t) => {
    const { filePath, content } = setup(t, RANGE * 4);
    const failing = RANGE * 2;
    const { url, requests } = await startRangeServer(t, content, (start) =>
      start === failing ? { status: 404 } : "ok"
    );

    await assert.rejects(
      download(url, filePath, content.length),
      (error: unknown) =>
        error instanceof ParallelRangeHttpStatusError &&
        error.statusCode === 404
    );
    assert.equal(requests.filter((r) => r.start === failing).length, 1);
  });

  it("reuses the probe response when ranges are larger than the probe", async (t) => {
    const { filePath, content } = setup(t, RANGE * 16);
    const { url, requests } = await startRangeServer(t, content);

    const { complete } = await download(url, filePath, content.length, {
      rangeSize: RANGE * 4,
    });

    assert.equal(complete, true);
    assert.deepEqual(fs.readFileSync(filePath), content);
    assert.equal(requests.filter((r) => r.start === 0).length, 1);
  });
});

describe("RangeConnectionLimit", () => {
  it("halves the limit down to one connection", () => {
    const limit = new RangeConnectionLimit(4, () => 0);
    limit.reduce();
    assert.equal(limit.current, 2);
    limit.reduce();
    assert.equal(limit.current, 1);
    limit.reduce();
    assert.equal(limit.current, 1);
  });

  it("adds one connection back per quiet recovery window", async () => {
    let now = 0;
    const limit = new RangeConnectionLimit(4, () => now);
    const signal = new AbortController().signal;
    limit.reduce();
    limit.reduce();
    now += CONNECTION_RECOVERY_MS - 1;
    await limit.acquire(signal);
    limit.release();
    assert.equal(limit.current, 1);
    now += 1;
    await limit.acquire(signal);
    limit.release();
    assert.equal(limit.current, 2);
    now += CONNECTION_RECOVERY_MS * 10;
    await limit.acquire(signal);
    limit.release();
    assert.equal(limit.current, 3);
  });
});

describe("getDefaultParallelRangeSize", () => {
  it("keeps 8 MiB ranges for files up to 8 GiB", () => {
    assert.equal(getDefaultParallelRangeSize(1024 * MiB), 8 * MiB);
    assert.equal(getDefaultParallelRangeSize(8 * 1024 * MiB), 8 * MiB);
  });

  it("grows ranges so a large file needs about a thousand requests", () => {
    const total = 81_791_934_521;
    const size = getDefaultParallelRangeSize(total);
    assert.equal(size, 80 * MiB);
    assert.ok(Math.ceil(total / size) <= 1024);
  });
});
