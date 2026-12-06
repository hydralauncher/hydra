import assert from "node:assert/strict";
import fs from "node:fs";
import { beforeEach, describe, it } from "node:test";
import ts from "typescript";
import type * as NeoCanaryModule from "./neo-canary";

const filename = "src/renderer/src/components/sidebar/neo-canary.ts";
const { outputText } = ts.transpileModule(fs.readFileSync(filename, "utf8"), {
  compilerOptions: {
    module: ts.ModuleKind.CommonJS,
    target: ts.ScriptTarget.ES2022,
  },
  fileName: filename,
});
const loadedModule = { exports: {} as typeof NeoCanaryModule };
new Function("module", "exports", outputText)(
  loadedModule,
  loadedModule.exports
);
const {
  getNeoCanaryVariant,
  reportNeoCanaryExposure,
  NEO_CANARY_FLAG,
  isUsableDistinctId,
} = loadedModule.exports;

interface Call {
  url: string;
  body: Record<string, unknown>;
}

let storage: Map<string, string>;
let calls: Call[];
let answers: unknown[];

const respond = (...next: unknown[]) => {
  answers = next;
};

beforeEach(() => {
  storage = new Map();
  calls = [];
  answers = [];

  Object.assign(globalThis, {
    window: {
      localStorage: {
        getItem: (key: string) => storage.get(key) ?? null,
        setItem: (key: string, value: string) => storage.set(key, value),
      },
    },
    fetch: async (url: string, init: { body: string }) => {
      calls.push({ url, body: JSON.parse(init.body) });
      const answer = answers.shift() ?? {};
      return { ok: true, json: async () => answer };
    },
  });
});

describe("getNeoCanaryVariant", () => {
  it("asks PostHog for the one flag and caches the variant", async () => {
    respond({
      flags: { [NEO_CANARY_FLAG]: { enabled: true, variant: "test" } },
    });

    assert.equal(await getNeoCanaryVariant("user_1"), "test");
    assert.equal(await getNeoCanaryVariant("user_1"), "test");

    assert.equal(calls.length, 1);
    assert.match(calls[0].url, /\/flags\/\?v=2$/);
    assert.equal(calls[0].body.distinct_id, "user_1");
    assert.deepEqual(calls[0].body.flag_keys_to_evaluate, [NEO_CANARY_FLAG]);
  });

  it("caches each user apart", async () => {
    respond(
      { flags: { [NEO_CANARY_FLAG]: { enabled: true, variant: "test" } } },
      { flags: { [NEO_CANARY_FLAG]: { enabled: true, variant: "control" } } }
    );

    assert.equal(await getNeoCanaryVariant("user_1"), "test");
    assert.equal(await getNeoCanaryVariant("user_2"), "control");
    assert.equal(calls.length, 2);
  });

  it("asks again after 12 hours", async () => {
    storage.set(
      "neo-canary:flag:user_1",
      JSON.stringify({ variant: "control", at: Date.now() - 13 * 3600_000 })
    );
    respond({
      flags: { [NEO_CANARY_FLAG]: { enabled: true, variant: "test" } },
    });

    assert.equal(await getNeoCanaryVariant("user_1"), "test");
    assert.equal(calls.length, 1);
  });

  it("caches a user the flag doesn't cover as null", async () => {
    respond({ flags: {} });

    assert.equal(await getNeoCanaryVariant("user_1"), null);
    assert.equal(await getNeoCanaryVariant("user_1"), null);
    assert.equal(calls.length, 1);
  });

  it("doesn't cache a flag that failed to compute", async () => {
    respond({ errorsWhileComputingFlags: true, flags: {} });

    assert.equal(await getNeoCanaryVariant("user_1"), null);
    assert.equal(storage.has("neo-canary:flag:user_1"), false);
  });

  it("returns the forced variant without asking PostHog", async () => {
    storage.set("neo-canary:force", "test");

    assert.equal(await getNeoCanaryVariant("user_1"), "test");
    assert.equal(calls.length, 0);
  });

  it("never sends an unusable distinct id", async () => {
    assert.equal(isUsableDistinctId("someone@example.com"), false);
    assert.equal(isUsableDistinctId("has space"), false);
    assert.equal(await getNeoCanaryVariant("someone@example.com"), null);
    assert.equal(calls.length, 0);
  });
});

describe("reportNeoCanaryExposure", () => {
  it("sends the exposure once per user and variant", async () => {
    await reportNeoCanaryExposure("user_1", "control");
    await reportNeoCanaryExposure("user_1", "control");

    assert.equal(calls.length, 1);
    assert.match(calls[0].url, /\/i\/v0\/e\/$/);
    assert.equal(calls[0].body.event, "$feature_flag_called");
    assert.equal(calls[0].body.distinct_id, "user_1");
    assert.deepEqual(calls[0].body.properties, {
      $feature_flag: NEO_CANARY_FLAG,
      $feature_flag_response: "control",
      $process_person_profile: false,
      $lib: "hydra-launcher",
    });

    await reportNeoCanaryExposure("user_1", "test");
    assert.equal(calls.length, 2);
  });

  it("sends nothing for users outside the experiment or when forced", async () => {
    await reportNeoCanaryExposure("user_1", null);
    await reportNeoCanaryExposure("user_1", false);
    storage.set("neo-canary:force", "test");
    await reportNeoCanaryExposure("user_1", "test");

    assert.equal(calls.length, 0);
  });
});
