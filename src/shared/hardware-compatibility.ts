import type { HardwareCompatibilityVerdict, SystemSpecs } from "@types";
import { getGpuScore } from "./gpu-tiers.js";
import type { ParsedRequirements } from "./requirements-parser.js";

/**
 * Share of each minimum a PC must reach. "meets" absorbs measuring noise
 * (8 GB of RAM shows as ~7.8 GB; GPU scores are approximate). Between "meets"
 * and "runs" the game is below the minimum but may still run on low settings.
 */
const THRESHOLDS = {
  ram: { meets: 0.9, runs: 0.7 },
  // Scores carry ~10% error, so near-equal cards (RX 6600 vs RTX 3060) meet
  gpu: { meets: 0.85, runs: 0.7 },
  vram: { meets: 0.9, runs: 0.65 },
} as const;

type CheckResult = "meets" | "below" | "fails";

const check = (
  have: number,
  need: number,
  { meets, runs }: { meets: number; runs: number }
): CheckResult => {
  if (have >= need * meets) return "meets";
  if (have >= need * runs) return "below";
  return "fails";
};

const is64BitArch = (arch: string) =>
  arch === "x64" || arch === "arm64" || arch === "ppc64" || arch === "s390x";

export const getBestGpuScore = (specs: SystemSpecs): number | null => {
  const scores = specs.gpus
    .map((gpu) => getGpuScore(gpu.name))
    .filter((score): score is number => score !== null);

  return scores.length > 0 ? Math.max(...scores) : null;
};

const getBestVramGb = (specs: SystemSpecs): number | null => {
  const sizes = specs.gpus
    .map((gpu) => gpu.vramGb)
    .filter((size): size is number => size !== null && size > 0);

  return sizes.length > 0 ? Math.max(...sizes) : null;
};

/**
 * Conservative: a game is "incompatible" only when a check clearly fails, and
 * "below_minimum" when the PC is somewhat under the minimum but may still run
 * it on low settings. Checks that cannot be made (unknown GPU, missing data)
 * are skipped. If no check could be made at all, the verdict is "unknown".
 */
export const evaluateCompatibility = (
  specs: SystemSpecs,
  requirements: ParsedRequirements | null
): HardwareCompatibilityVerdict => {
  if (!requirements) return "unknown";

  const results: CheckResult[] = [];

  // Not something lower settings can fix
  if (requirements.is64BitOnly) {
    if (!is64BitArch(specs.arch)) return "incompatible";
    results.push("meets");
  }

  if (requirements.ramGb !== null && specs.totalMemoryGb > 0) {
    results.push(
      check(specs.totalMemoryGb, requirements.ramGb, THRESHOLDS.ram)
    );
  }

  const userGpuScore = getBestGpuScore(specs);
  const requiredScores = requirements.gpuNames
    .map((name) => getGpuScore(name))
    .filter((score): score is number => score !== null);

  if (userGpuScore !== null && requiredScores.length > 0) {
    // Any of the listed alternatives is enough, so compare with the weakest
    const required = Math.min(...requiredScores);
    results.push(check(userGpuScore, required, THRESHOLDS.gpu));
  }

  const userVram = getBestVramGb(specs);
  if (requirements.vramGb !== null && userVram !== null) {
    results.push(check(userVram, requirements.vramGb, THRESHOLDS.vram));
  }

  if (results.length === 0) return "unknown";
  if (results.includes("fails")) return "incompatible";
  if (results.includes("below")) return "below_minimum";
  return "compatible";
};
