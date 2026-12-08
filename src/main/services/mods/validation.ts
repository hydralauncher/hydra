import type { ThunderstorePackage } from "../../../types/mods.types";

// Thunderstore package ids are "Owner-Name" with letters, digits and underscores
// only; versions are dotted numbers. Anything else must never reach a file path.
const PACKAGE_ID_RE = /^[A-Za-z0-9_]+-[A-Za-z0-9_]+$/;
const VERSION_RE = /^[0-9]+([.][0-9]+)*$/;

export const isValidPackageId = (id: string): boolean => PACKAGE_ID_RE.test(id);

export const isValidVersion = (version: string): boolean =>
  VERSION_RE.test(version);

/**
 * Drops packages and versions with names or versions that could escape the
 * Mods folder when used in a path, whether they come from the live index or
 * from an older cache file on disk.
 */
export const sanitizePackages = (
  packages: ThunderstorePackage[]
): ThunderstorePackage[] =>
  packages
    .filter((pkg) => isValidPackageId(pkg.fullName))
    .map((pkg) => ({
      ...pkg,
      versions: pkg.versions.filter((v) => isValidVersion(v.version)),
    }))
    .filter((pkg) => pkg.versions.length > 0);
