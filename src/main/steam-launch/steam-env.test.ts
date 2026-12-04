import assert from "node:assert/strict";
import { test } from "node:test";

import {
  isSteamLaunchDeepLink,
  isValidSteamLaunchToken,
  pickSteamEnv,
  stripSteamEnv,
} from "./steam-env.js";

const STEAM_ENV = {
  HOME: "/home/user",
  SteamGameId: "12345678901234",
  SteamOverlayGameId: "12345678901234",
  STEAM_COMPAT_DATA_PATH: "/steam/compatdata/1",
  STEAM_GAMESCOPE_VIRTUAL_WHITE: "1",
  SDL_GAMECONTROLLERCONFIG: "mapping",
  ENABLE_VK_LAYER_VALVE_steam_overlay_1: "1",
  LD_PRELOAD:
    "/usr/lib/libsomething.so:/steam/ubuntu12_64/gameoverlayrenderer.so",
};

test("picks Steam's overlay, input and Game Mode variables for the game", () => {
  const picked = pickSteamEnv(STEAM_ENV);
  assert.equal(picked.SteamGameId, "12345678901234");
  assert.equal(picked.SDL_GAMECONTROLLERCONFIG, "mapping");
  assert.equal(picked.ENABLE_VK_LAYER_VALVE_steam_overlay_1, "1");
  assert.equal(picked.STEAM_GAMESCOPE_VIRTUAL_WHITE, "1");
  assert.equal(picked.LD_PRELOAD, "/steam/ubuntu12_64/gameoverlayrenderer.so");
  assert.equal(picked.STEAM_COMPAT_DATA_PATH, undefined);
  assert.equal(picked.HOME, undefined);
});

test("starts Hydra without Steam's hooks", () => {
  const clean = stripSteamEnv(STEAM_ENV);
  assert.deepEqual(Object.keys(clean), ["HOME", "STEAM_COMPAT_DATA_PATH"]);
});

test("recognises the Steam shortcut deep link", () => {
  assert.ok(
    isSteamLaunchDeepLink("hydralauncher://run?shop=steam&objectId=1&steam=1")
  );
  assert.ok(
    !isSteamLaunchDeepLink("hydralauncher://run?shop=steam&objectId=1")
  );
  assert.ok(!isSteamLaunchDeepLink("hydralauncher://profile?steam=1"));
  assert.ok(!isSteamLaunchDeepLink("--steam=1"));
});

test("only accepts generated launch tokens", () => {
  assert.ok(isValidSteamLaunchToken("0b9c1b8e-2f0a-4c1e-9a43-5d7c2b1e8f00"));
  assert.ok(!isValidSteamLaunchToken("../../etc/passwd"));
  assert.ok(!isValidSteamLaunchToken(undefined));
});
