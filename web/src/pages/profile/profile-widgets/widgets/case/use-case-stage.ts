import { useCallback, useEffect, useRef, useState } from "react";
import { logger } from "@renderer/logger";
import { prefersReducedMotion } from "../../canvas/drop-motion";
import type { GameCase, CaseScans } from "./case-api";
import type { CaseSettings } from "./case-settings-model";
import type { CaseGame, CaseHandlers } from "./engine/player.js";

type PlayerModule = typeof import("./case-player");

const WEAR = { mint: 0, played: 1, loved: 2 } as const;
const STAMP_MS = 520;
const STAMP: Keyframe[] = [
  { transform: "none" },
  { transform: "scale(1.05) rotate(1.6deg)", offset: 0.22 },
  { transform: "scale(0.975) rotate(-0.9deg)", offset: 0.5 },
  { transform: "scale(1.008) rotate(0.3deg)", offset: 0.76 },
  { transform: "none" },
];

/** Scans from countries the engine has no size for use the European case. */
const engineRegion = (region: string) => (region === "other" ? "eu" : region);

const toEngineGame = (
  found: GameCase,
  scans: CaseScans,
  condition: CaseSettings["condition"]
): CaseGame => ({
  title: found.title,
  platform: found.platform,
  region: engineRegion(scans.region),
  wear: WEAR[condition],
  art: scans,
});

interface CaseStageOptions {
  id: string;
  found: GameCase;
  scans: CaseScans;
  config: CaseSettings;
  width: number;
  height: number;
  isEditing: boolean;
  onLand: (power: number) => void;
}

/** Draws a case into a canvas and plays the changes of its settings. */
export function useCaseStage({
  id,
  found,
  scans,
  config,
  width,
  height,
  isEditing,
  onLand,
}: CaseStageOptions) {
  const [module, setModule] = useState<PlayerModule | null>(null);
  const [canvas, setCanvas] = useState<HTMLCanvasElement | null>(null);
  const [status, setStatus] = useState<"loading" | "ready" | "failed">(
    "loading"
  );
  const landRef = useRef(onLand);
  landRef.current = onLand;
  const hasSize = width > 0 && height > 0;

  useEffect(() => {
    let cancelled = false;
    import("./case-player")
      .then((loaded) => {
        if (!cancelled) setModule(loaded);
      })
      .catch((error: unknown) => {
        logger.error(error);
        if (!cancelled) setStatus("failed");
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const { angle, turntable, hover, drag, condition } = config;
  const isLive = Boolean(module && canvas && hasSize);

  useEffect(() => {
    if (!module || !hasSize) return;
    module.casePlayer.view(id, {
      width,
      height,
      rest: module.ANGLES[angle],
      turntable,
      hover,
      drag: drag && !isEditing,
      onPaint: () => setStatus("ready"),
      onSwap: () => landRef.current(1),
    });
  }, [
    module,
    hasSize,
    id,
    width,
    height,
    angle,
    turntable,
    hover,
    drag,
    isEditing,
  ]);

  useEffect(() => {
    if (!module || !isLive) return undefined;
    module.casePlayer.attach(id, canvas);
    return () => module.casePlayer.attach(id, null);
  }, [module, isLive, id, canvas]);

  const shownRef = useRef<{ scans: CaseScans; condition: string } | null>(null);
  useEffect(() => {
    if (!module) return undefined;
    return () => {
      shownRef.current = null;
      module.removeCaseView(id);
    };
  }, [module, id]);

  useEffect(() => {
    if (!module || !isLive || !canvas) return undefined;
    const before = shownRef.current;
    if (before?.scans === scans && before.condition === condition) {
      return undefined;
    }
    let cancelled = false;
    const isNewGame = before !== null && before.scans !== scans;
    const isNewWear = before !== null && before.condition !== condition;
    shownRef.current = { scans, condition };
    // A context the browser refuses throws inside show().
    module.casePlayer
      .show(id, toEngineGame(found, scans, condition), { whirl: isNewGame })
      .then(() => {
        if (cancelled || !isNewWear || prefersReducedMotion()) return;
        canvas.animate(STAMP, { duration: STAMP_MS, easing: "ease-out" });
      })
      .catch((error: unknown) => {
        logger.error(error);
        if (!cancelled) setStatus("failed");
      });
    return () => {
      cancelled = true;
    };
  }, [module, isLive, canvas, id, found, scans, condition]);

  const previousRef = useRef({ angle, hover, drag });
  useEffect(() => {
    const before = previousRef.current;
    previousRef.current = { angle, hover, drag };
    if (!module || !isEditing || status !== "ready") return;
    if (before.angle !== angle) module.casePlayer.present(id);
    if (!before.hover && hover) module.casePlayer.peek(id);
    if (!before.drag && drag) module.casePlayer.nudge(id);
  }, [module, isEditing, status, id, angle, hover, drag]);

  const handlers: CaseHandlers | null =
    module && status === "ready"
      ? module.casePlayer.handlers(id, () => module.casePlayer.toggle(id))
      : null;

  return { canvasRef: useCallback(setCanvas, []), status, handlers };
}
