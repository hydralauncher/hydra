import assert from "node:assert/strict";
import { test } from "node:test";

import { buildSystemdRunArgs } from "./start-outside-steam.js";

test("starts Hydra as a user service with its environment", () => {
  const args = buildSystemdRunArgs(
    "hydra-steam-launch-1",
    "/opt/Hydra.AppImage",
    ["hydralauncher://run?shop=steam&objectId=1&steam=1"],
    {
      DISPLAY: ":0",
      WAYLAND_DISPLAY: "wayland-0",
      "BAD-NAME": "x",
      UNSET: undefined,
    }
  );

  assert.deepEqual(args, [
    "--user",
    "--quiet",
    "--collect",
    "--service-type=exec",
    "--unit=hydra-steam-launch-1",
    "--property=KillMode=process",
    "--setenv=DISPLAY=:0",
    "--setenv=WAYLAND_DISPLAY=wayland-0",
    "--",
    "/opt/Hydra.AppImage",
    "hydralauncher://run?shop=steam&objectId=1&steam=1",
  ]);
});
