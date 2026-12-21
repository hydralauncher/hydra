import { bridge } from "@renderer/platform";
import { HydraApiError } from "@renderer/platform/hydra-api";
import type { GameShop } from "@types";

export interface CaseScans {
  region: string;
  front: string;
  back: string;
  spine: string | null;
  media: string | null;
  logo: string | null;
}

export interface GameCase {
  shop: GameShop;
  objectId: string;
  title: string;
  platform: string;
  releaseYear: number | null;
  art: CaseScans;
  regions: CaseScans[];
}

export interface CaseSearchEdge {
  shop: GameShop;
  objectId: string;
  title: string;
  platform: string;
  releaseYear: number | null;
  coverUrl: string | null;
}

export interface CaseSearchPage {
  edges: CaseSearchEdge[];
  nextCursor: number | null;
}

const NOT_FOUND = 404;
const known = new Map<string, GameCase | null>();

/** undefined when the case was not loaded yet, null when the game has none. */
export const knownGameCase = (objectId: string) => known.get(objectId);

export function rememberGameCase(objectId: string, found: GameCase | null) {
  if (!known.has(objectId)) known.set(objectId, found);
}

export async function loadGameCase(objectId: string) {
  if (known.has(objectId)) return;
  try {
    const found = await bridge.hydraApi.get<GameCase>(
      `/catalogue/launchbox/${encodeURIComponent(objectId)}/case`,
      { needsAuth: false }
    );
    rememberGameCase(objectId, found);
  } catch (error) {
    if (!(error instanceof HydraApiError) || error.status !== NOT_FOUND) {
      throw error;
    }
    rememberGameCase(objectId, null);
  }
}

export const searchGameCases = (params: {
  title?: string;
  platform?: string;
  cursor?: number;
}) =>
  bridge.hydraApi.get<CaseSearchPage>("/catalogue/search/game-cases", {
    needsAuth: false,
    params,
  });
