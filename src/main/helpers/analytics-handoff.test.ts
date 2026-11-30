import { describe, it } from "node:test";
import assert from "node:assert";

import {
  appendAnalyticsHandoff,
  parseAnalyticsHandoff,
  setAnalyticsHandoff,
} from "./analytics-handoff.ts";

describe("parseAnalyticsHandoff", () => {
  it("accepts an anonymous id and a user id", () => {
    assert.deepEqual(
      parseAnalyticsHandoff({
        distinctId: "0190aaaa-bbbb-7ccc-8ddd-eeeeffff0000",
        isIdentified: false,
      }),
      {
        distinctId: "0190aaaa-bbbb-7ccc-8ddd-eeeeffff0000",
        isIdentified: false,
      }
    );
    assert.deepEqual(
      parseAnalyticsHandoff({ distinctId: "AbCd1234", isIdentified: true }),
      { distinctId: "AbCd1234", isIdentified: true }
    );
  });

  it("rejects emails and values that are not ids", () => {
    for (const value of [
      null,
      undefined,
      "AbCd1234",
      {},
      { distinctId: "user@example.com", isIdentified: true },
      { distinctId: "a b", isIdentified: false },
      { distinctId: "", isIdentified: false },
      { distinctId: 12345678, isIdentified: true },
    ]) {
      assert.equal(parseAnalyticsHandoff(value), null, JSON.stringify(value));
    }
  });
});

describe("appendAnalyticsHandoff", () => {
  it("adds the id next to the parameters already there", () => {
    const searchParams = new URLSearchParams({ lng: "pt", token: "secret" });

    appendAnalyticsHandoff(searchParams, {
      distinctId: "AbCd1234",
      isIdentified: true,
    });

    assert.equal(
      searchParams.toString(),
      "lng=pt&token=secret&ph_device_id=AbCd1234&ph_identified=1"
    );
  });

  it("leaves ph_identified out for an anonymous id", () => {
    const searchParams = new URLSearchParams({ lng: "en" });

    appendAnalyticsHandoff(searchParams, {
      distinctId: "0190aaaa-bbbb-7ccc-8ddd-eeeeffff0000",
      isIdentified: false,
    });

    assert.equal(
      searchParams.toString(),
      "lng=en&ph_device_id=0190aaaa-bbbb-7ccc-8ddd-eeeeffff0000"
    );
  });

  it("uses what the renderer last reported", () => {
    const searchParams = new URLSearchParams();

    setAnalyticsHandoff({ distinctId: "AbCd1234", isIdentified: true });
    appendAnalyticsHandoff(searchParams);
    assert.equal(searchParams.get("ph_device_id"), "AbCd1234");

    const cleared = new URLSearchParams({ lng: "en" });
    setAnalyticsHandoff(null);
    appendAnalyticsHandoff(cleared);
    assert.equal(cleared.toString(), "lng=en");
  });
});
