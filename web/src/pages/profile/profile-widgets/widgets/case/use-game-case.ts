import { useEffect, useState } from "react";
import { logger } from "@renderer/logger";
import type { WidgetSettings } from "../../layout/layout-document";
import type { GameRef } from "../favgames-settings-model";
import { useWidgetSeed } from "../overview-seed";
import {
  knownGameCase,
  loadGameCase,
  rememberGameCase,
  type GameCase,
} from "./case-api";
import { readLogo, type CaseLogo } from "./engine/logo.js";

export type GameCaseState =
  | { status: "loading" | "failed" }
  | { status: "ready"; found: GameCase | null };

export function useGameCase(
  widgetId: string,
  settings: WidgetSettings,
  game: GameRef | null
): GameCaseState {
  const seed = useWidgetSeed(widgetId, settings, "case");
  const objectId = game?.objectId ?? null;
  const [failedId, setFailedId] = useState<string | null>(null);
  const [, refresh] = useState(0);

  if (seed && objectId) {
    rememberGameCase(objectId, (seed.case ?? null) as GameCase | null);
  }
  const found = objectId ? knownGameCase(objectId) : null;
  const needsLoad = found === undefined;

  useEffect(() => {
    if (!objectId || !needsLoad) return undefined;
    let cancelled = false;
    setFailedId(null);
    loadGameCase(objectId)
      .then(() => {
        if (!cancelled) refresh((count) => count + 1);
      })
      .catch((error: unknown) => {
        logger.error(error);
        if (!cancelled) setFailedId(objectId);
      });
    return () => {
      cancelled = true;
    };
  }, [objectId, needsLoad]);

  if (found !== undefined) return { status: "ready", found };
  return { status: failedId === objectId ? "failed" : "loading" };
}

const logos = new Map<string, CaseLogo | null>();

/** undefined while the logo loads, null when there is none to show. */
export function useCaseLogo(url: string | null): CaseLogo | null | undefined {
  const [, refresh] = useState(0);

  useEffect(() => {
    if (!url || logos.has(url)) return undefined;
    let cancelled = false;
    const image = new Image();
    image.crossOrigin = "anonymous";
    const finish = (logo: CaseLogo | null) => {
      logos.set(url, logo);
      if (!cancelled) refresh((count) => count + 1);
    };
    image.onload = () => finish(readLogo(image));
    image.onerror = () => finish(null);
    image.src = url;
    return () => {
      cancelled = true;
    };
  }, [url]);

  return url ? logos.get(url) : null;
}
