import { test } from "node:test";
import assert from "node:assert/strict";
import {
  assertLaunchNotCancelled,
  cancelPendingLaunch,
  clearPendingLaunchCancellation,
  getLaunchEnvOverride,
  LaunchCancelledError,
  setLaunchEnvOverride,
  takeLaunchEnvOverride,
} from "./launch-env-overrides.js";

test("the Steam environment survives a fallback launch until it is taken", () => {
  setLaunchEnvOverride("steam:1", { SteamGameId: "42" });
  assert.deepEqual(getLaunchEnvOverride("steam:1"), { SteamGameId: "42" });
  assert.deepEqual(getLaunchEnvOverride("steam:1"), { SteamGameId: "42" });
  assert.deepEqual(takeLaunchEnvOverride("steam:1"), { SteamGameId: "42" });
  assert.deepEqual(getLaunchEnvOverride("steam:1"), {});
});

test("a launch stopped from Steam throws before the game is spawned", () => {
  assert.doesNotThrow(() => assertLaunchNotCancelled("steam:2"));
  cancelPendingLaunch("steam:2");
  assert.throws(
    () => assertLaunchNotCancelled("steam:2"),
    (error) => error instanceof LaunchCancelledError
  );
  clearPendingLaunchCancellation("steam:2");
  assert.doesNotThrow(() => assertLaunchNotCancelled("steam:2"));
});
