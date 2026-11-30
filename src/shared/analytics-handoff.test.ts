import { describe, it } from "node:test";
import assert from "node:assert";

import {
  ANALYTICS_ID_MAX_LENGTH,
  appendAnalyticsHandoffParams,
  isAnalyticsId,
} from "./analytics-handoff.js";

describe("isAnalyticsId", () => {
  it("accepts an anonymous id and a user id", () => {
    assert.equal(isAnalyticsId("0190aaaa-bbbb-7ccc-8ddd-eeeeffff0000"), true);
    assert.equal(isAnalyticsId("AbCd1234"), true);
  });

  it("accepts an id up to the length limit and none past it", () => {
    assert.equal(isAnalyticsId("a".repeat(ANALYTICS_ID_MAX_LENGTH)), true);
    assert.equal(isAnalyticsId("a".repeat(ANALYTICS_ID_MAX_LENGTH + 1)), false);
  });

  it("rejects emails and values that are not ids", () => {
    for (const value of ["", "user@example.com", "a b", "a\nb", 42, null]) {
      assert.equal(isAnalyticsId(value), false);
    }
  });
});

describe("appendAnalyticsHandoffParams", () => {
  it("adds an identified user's id and keeps the other params", () => {
    const searchParams = new URLSearchParams("lng=en&trigger=profile");
    appendAnalyticsHandoffParams(searchParams, {
      distinctId: "AbCd1234",
      isIdentified: true,
    });

    assert.equal(
      searchParams.toString(),
      "lng=en&trigger=profile&ph_device_id=AbCd1234&ph_identified=1"
    );
  });

  it("replaces the previous account's handoff", () => {
    const searchParams = new URLSearchParams(
      "ph_device_id=AccountA&ph_identified=1"
    );
    appendAnalyticsHandoffParams(searchParams, {
      distinctId: "AccountB",
      isIdentified: true,
    });

    assert.equal(searchParams.get("ph_device_id"), "AccountB");
  });

  it("leaves ph_identified out for an anonymous id and adds nothing without a handoff", () => {
    const searchParams = new URLSearchParams();
    appendAnalyticsHandoffParams(searchParams, null);
    assert.equal(searchParams.toString(), "");

    appendAnalyticsHandoffParams(searchParams, {
      distinctId: "0190aaaa-bbbb-7ccc-8ddd-eeeeffff0000",
      isIdentified: false,
    });
    assert.equal(
      searchParams.toString(),
      "ph_device_id=0190aaaa-bbbb-7ccc-8ddd-eeeeffff0000"
    );
  });
});
