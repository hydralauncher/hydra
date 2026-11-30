import assert from "node:assert/strict";
import { describe, it } from "node:test";
// @ts-ignore The Node ESM test runner requires the source extension.
import { paywallTrigger } from "./paywall-trigger.ts";

describe("paywallTrigger", () => {
  it("maps achievement features to achievements", () => {
    assert.equal(paywallTrigger("achievements"), "achievements");
    assert.equal(paywallTrigger("achievements-points"), "achievements");
  });

  it("maps backup to saves", () => {
    assert.equal(paywallTrigger("backup"), "saves");
  });

  it("keeps features the spec does not name", () => {
    assert.equal(paywallTrigger("customization"), "customization");
    assert.equal(paywallTrigger("vikingfile"), "vikingfile");
  });

  it("uses direct when the paywall opened with no feature", () => {
    assert.equal(paywallTrigger(undefined), "direct");
  });
});
