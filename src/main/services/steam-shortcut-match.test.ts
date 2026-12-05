import assert from "node:assert/strict";
import { test } from "node:test";

import type { Game, SteamShortcut } from "@types";
import {
  findCompatToolBlock,
  isHydraSteamShortcut,
  toUnsigned,
} from "./steam-shortcut-match.js";

const CONFIG = `"InstallConfigStore"
{
\t"Software"
\t{
\t\t"Valve"
\t\t{
\t\t\t"Steam"
\t\t\t{
\t\t\t\t"CompatToolMapping"
\t\t\t\t{
\t\t\t\t\t"0"
\t\t\t\t\t{
\t\t\t\t\t\t"name"\t\t"proton_experimental"
\t\t\t\t\t\t"config"\t\t""
\t\t\t\t\t}
\t\t\t\t\t"3221225472"
\t\t\t\t\t{
\t\t\t\t\t\t"name"\t\t"GE-Proton10-34"
\t\t\t\t\t\t"config"\t\t""
\t\t\t\t\t\t"priority"\t\t"250"
\t\t\t\t\t}
\t\t\t\t}
\t\t\t\t"3221225472"
\t\t\t\t{
\t\t\t\t\t"name"\t\t"outside the mapping"
\t\t\t\t}
\t\t\t}
\t\t}
\t}
}
`;

test("finds the compatibility tool forced on a shortcut", () => {
  const block = findCompatToolBlock(CONFIG, 3221225472);
  assert.equal(block?.name, "GE-Proton10-34");

  const without = CONFIG.slice(0, block!.start) + CONFIG.slice(block!.end);
  assert.equal(findCompatToolBlock(without, 3221225472), null);
  assert.equal(findCompatToolBlock(without, 0)?.name, "proton_experimental");
  assert.ok(without.includes('"outside the mapping"'));
  // Braces stay balanced after removing the entry.
  assert.equal(without.split("{").length, without.split("}").length);
});

test("matches signed appids from shortcuts.vdf", () => {
  const signed = 3221225472 | 0;
  assert.ok(signed < 0);
  assert.equal(findCompatToolBlock(CONFIG, signed)?.name, "GE-Proton10-34");
  assert.equal(toUnsigned(signed), 3221225472);
});

test("returns null without a mapping section", () => {
  assert.equal(findCompatToolBlock('"Steam" { }', 1), null);
});

test("recognises shortcuts that start the game through Hydra", () => {
  const game = { shop: "steam", objectId: "1245620" } as Game;
  const shortcut = (LaunchOptions: string) =>
    ({ LaunchOptions }) as SteamShortcut;

  assert.ok(
    isHydraSteamShortcut(
      shortcut('"hydralauncher://run?shop=steam&objectId=1245620&steam=1"'),
      game
    )
  );
  assert.ok(
    !isHydraSteamShortcut(
      shortcut('"hydralauncher://run?shop=steam&objectId=999&steam=1"'),
      game
    )
  );
  assert.ok(!isHydraSteamShortcut(shortcut(""), game));
});
