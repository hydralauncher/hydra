import { describe, it } from "node:test";
import assert from "node:assert";

import {
  ANALYTICS_FALLBACK_LOCALE,
  toAnalyticsLocale,
} from "./analytics-locale.js";

describe("toAnalyticsLocale", () => {
  it("keeps a language that has no region", () => {
    for (const language of ["en", "es", "ru", "pt"]) {
      assert.equal(toAnalyticsLocale(language), language);
    }
  });

  it("drops the region", () => {
    assert.equal(toAnalyticsLocale("pt-BR"), "pt");
    assert.equal(toAnalyticsLocale("pt-PT"), "pt");
    assert.equal(toAnalyticsLocale("en_US"), "en");
    assert.equal(toAnalyticsLocale("zh-Hant-TW"), "zh");
  });

  it("ignores case and surrounding spaces", () => {
    assert.equal(toAnalyticsLocale(" PT-br "), "pt");
    assert.equal(toAnalyticsLocale("EN"), "en");
  });

  it("falls back when the language is not known", () => {
    for (const language of [undefined, null, "", " ", "-BR", "12", 42, {}]) {
      assert.equal(toAnalyticsLocale(language), ANALYTICS_FALLBACK_LOCALE);
    }
  });
});
