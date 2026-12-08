import test from "node:test";
import assert from "node:assert/strict";
import {
  isValidPackageId,
  isValidVersion,
  sanitizePackages,
} from "./validation.js";
import type { ThunderstorePackage } from "../../../types/mods.types";

const pkg = (fullName: string, versions: string[]): ThunderstorePackage => ({
  fullName,
  owner: "",
  name: "",
  description: "",
  icon: "",
  rating: 0,
  downloads: 0,
  categories: [],
  isDeprecated: false,
  isNsfw: false,
  dateUpdated: "",
  packageUrl: "",
  versions: versions.map((version) => ({
    version,
    dependencies: [],
    downloadUrl: "",
    fileSize: 1,
  })),
});

test("accepts normal Thunderstore package ids and versions", () => {
  assert.ok(isValidPackageId("bbepis-BepInExPack"));
  assert.ok(isValidPackageId("Owner_1-Mod_Name_2"));
  assert.ok(isValidVersion("1.0.0"));
  assert.ok(isValidVersion("5.4.2100"));
  assert.ok(isValidVersion("7"));
});

test("rejects ids and versions that could escape a folder", () => {
  for (const id of [
    "../evil-Mod",
    "a/b-c",
    "a\\b-c",
    "Owner-Name-Extra",
    "NoDash",
    "-Name",
    "Owner-",
    "Owner-Na me",
    "",
  ]) {
    assert.equal(isValidPackageId(id), false, `id "${id}"`);
  }
  for (const version of [
    "../1.0",
    "1..2",
    "1.0.0-beta",
    "1.0/..",
    "",
    "v1.0",
  ]) {
    assert.equal(isValidVersion(version), false, `version "${version}"`);
  }
});

test("sanitizePackages drops bad packages and bad versions", () => {
  const result = sanitizePackages([
    pkg("Good-Mod", ["1.0.0", "../2.0", "0.9.0"]),
    pkg("../Bad-Mod", ["1.0.0"]),
    pkg("Only-BadVersions", ["x", "../y"]),
  ]);
  assert.deepEqual(
    result.map((p) => p.fullName),
    ["Good-Mod"]
  );
  assert.deepEqual(
    result[0].versions.map((v) => v.version),
    ["1.0.0", "0.9.0"]
  );
});
