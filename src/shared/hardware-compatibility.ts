import type { HardwareCompatibilityVerdict, SystemSpecs } from "@types";
import { getGpuScore, isIntegratedGpu } from "./gpu-tiers.js";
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

interface GpuCard {
  score: number | null;
  vramGb: number | null;
}

const VERDICT_RANK: Record<HardwareCompatibilityVerdict, number> = {
  incompatible: 0,
  unknown: 1,
  below_minimum: 2,
  compatible: 3,
};

/**
 * The cards to evaluate. Each card's speed and memory are checked together,
 * so a fast 2 GB card plus a slow 8 GB card never count as one good card.
 * Cards with an unknown name (e.g. a generic "AMD Radeon Graphics" iGPU) only
 * count when no card has a known score; otherwise they would let every game
 * through on PCs that pair them with a known, weaker card.
 */
const getGpuCards = (specs: SystemSpecs): GpuCard[] => {
  const cards = specs.gpus.map((gpu) => ({
    score: getGpuScore(gpu.name),
    vramGb:
      gpu.vramGb !== null && gpu.vramGb > 0 && !isIntegratedGpu(gpu.name)
        ? gpu.vramGb
        : null,
  }));

  const known = cards.filter((card) => card.score !== null);
  if (known.length > 0) return known;
  return cards.length > 0 ? cards : [{ score: null, vramGb: null }];
};

const toVerdict = (results: CheckResult[]): HardwareCompatibilityVerdict => {
  if (results.length === 0) return "unknown";
  if (results.includes("fails")) return "incompatible";
  if (results.includes("below")) return "below_minimum";
  return "compatible";
};

/**
 * Conservative: a game is "incompatible" only when a check clearly fails, and
 * "below_minimum" when the PC is somewhat under the minimum but may still run
 * it on low settings. Checks that cannot be made (unknown GPU, missing data)
 * are skipped. If no check could be made at all, the verdict is "unknown".
 * With several GPUs, the best single card decides.
 */
export const evaluateCompatibility = (
  specs: SystemSpecs,
  requirements: ParsedRequirements | null
): HardwareCompatibilityVerdict => {
  if (!requirements) return "unknown";

  const systemResults: CheckResult[] = [];

  // Not something lower settings can fix
  if (requirements.is64BitOnly) {
    if (!is64BitArch(specs.arch)) return "incompatible";
    systemResults.push("meets");
  }

  if (requirements.ramGb !== null && specs.totalMemoryGb > 0) {
    systemResults.push(
      check(specs.totalMemoryGb, requirements.ramGb, THRESHOLDS.ram)
    );
  }

  const requiredScores = requirements.gpuNames
    .map((name) => getGpuScore(name))
    .filter((score): score is number => score !== null);
  // Any of the listed alternatives is enough, so compare with the weakest
  const requiredScore =
    requiredScores.length > 0 ? Math.min(...requiredScores) : null;

  const verdicts = getGpuCards(specs).map((card) => {
    const results = [...systemResults];

    if (card.score !== null && requiredScore !== null) {
      results.push(check(card.score, requiredScore, THRESHOLDS.gpu));
    }

    if (card.vramGb !== null && requirements.vramGb !== null) {
      results.push(check(card.vramGb, requirements.vramGb, THRESHOLDS.vram));
    }

    return toVerdict(results);
  });

  return verdicts.reduce<HardwareCompatibilityVerdict>(
    (best, verdict) =>
      VERDICT_RANK[verdict] > VERDICT_RANK[best] ? verdict : best,
    "incompatible"
  );
};
