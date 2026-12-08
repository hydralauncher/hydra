import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { ensureDownloaded } from "./download-cache.js";
import { parseModsError } from "../../../shared/mods-errors.js";

const makeDir = () => fs.mkdtempSync(path.join(os.tmpdir(), "mods-dl-"));
const step = (fileSize: number) => ({
  fullName: "A-Mod",
  downloadUrl: "https://example.invalid/a.zip",
  fileSize,
});
const noProgress = () => {};
const leftovers = (dir: string) =>
  fs.readdirSync(dir).filter((name) => name.endsWith(".part"));

test("a complete download is cached under its final name", async () => {
  const dir = makeDir();
  const zip = path.join(dir, "A-Mod-1.0.0.zip");
  await ensureDownloaded(step(5), zip, noProgress, async (_u, dest) => {
    fs.writeFileSync(dest, "hello");
  });
  assert.equal(fs.readFileSync(zip, "utf8"), "hello");
  assert.deepEqual(leftovers(dir), []);
});

test("an interrupted download leaves nothing behind and can be retried", async () => {
  const dir = makeDir();
  const zip = path.join(dir, "A-Mod-1.0.0.zip");

  await assert.rejects(
    ensureDownloaded(step(5), zip, noProgress, async (_u, dest) => {
      fs.writeFileSync(dest, "he");
      throw new Error("connection dropped");
    }),
    /connection dropped/
  );
  assert.equal(fs.existsSync(zip), false);
  assert.deepEqual(leftovers(dir), []);

  // The retry must download again instead of trusting a truncated file.
  await ensureDownloaded(step(5), zip, noProgress, async (_u, dest) => {
    fs.writeFileSync(dest, "hello");
  });
  assert.equal(fs.readFileSync(zip, "utf8"), "hello");
});

test("a short read is rejected even if the stream ended cleanly", async () => {
  const dir = makeDir();
  const zip = path.join(dir, "A-Mod-1.0.0.zip");

  await assert.rejects(
    ensureDownloaded(step(10), zip, noProgress, async (_u, dest) => {
      fs.writeFileSync(dest, "short");
    }),
    (error: Error) => {
      assert.equal(parseModsError(error.message)?.code, "download_incomplete");
      return true;
    }
  );
  assert.equal(fs.existsSync(zip), false);
  assert.deepEqual(leftovers(dir), []);
});

test("a complete cached zip is reused without downloading", async () => {
  const dir = makeDir();
  const zip = path.join(dir, "A-Mod-1.0.0.zip");
  fs.writeFileSync(zip, "hello");

  let called = false;
  await ensureDownloaded(step(5), zip, noProgress, async () => {
    called = true;
  });
  assert.equal(called, false);
});

test("a truncated cached zip from an older run is replaced", async () => {
  const dir = makeDir();
  const zip = path.join(dir, "A-Mod-1.0.0.zip");
  fs.writeFileSync(zip, "he"); // left by a previous broken download

  await ensureDownloaded(step(5), zip, noProgress, async (_u, dest) => {
    fs.writeFileSync(dest, "hello");
  });
  assert.equal(fs.readFileSync(zip, "utf8"), "hello");
});

test("two simultaneous downloads of the same package don't corrupt each other", async () => {
  const dir = makeDir();
  const zip = path.join(dir, "A-Mod-1.0.0.zip");
  const slowDownload = async (_u: string, dest: string) => {
    fs.writeFileSync(dest, "hel");
    await new Promise((resolve) => setTimeout(resolve, 20));
    fs.appendFileSync(dest, "lo");
  };

  await Promise.all([
    ensureDownloaded(step(5), zip, noProgress, slowDownload),
    ensureDownloaded(step(5), zip, noProgress, slowDownload),
  ]);

  assert.equal(fs.readFileSync(zip, "utf8"), "hello");
  assert.deepEqual(leftovers(dir), []);
});

test("an unknown expected size still rejects an empty file", async () => {
  const dir = makeDir();
  const zip = path.join(dir, "A-Mod-1.0.0.zip");
  await assert.rejects(
    ensureDownloaded(step(0), zip, noProgress, async (_u, dest) => {
      fs.writeFileSync(dest, "");
    })
  );
  assert.equal(fs.existsSync(zip), false);
});
