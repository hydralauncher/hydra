import { useEffect, useState } from "react";

import type { GameShop } from "@types";

import { bridge } from "@renderer/platform";
import type { RivalGameRef } from "./rival";

export interface LinkedGameAssets extends RivalGameRef {
  title: string;
  coverImageUrl: string | null;
  heroImageUrl: string | null;
}

// The title and art of a game that a link opened and the viewer's list of
// games does not have.
export function useLinkedGame(game: RivalGameRef | null) {
  const [assets, setAssets] = useState<LinkedGameAssets | null>(null);
  const shop = game?.shop ?? null;
  const objectId = game?.objectId ?? null;

  useEffect(() => {
    if (!shop || !objectId) {
      setAssets(null);
      return;
    }

    let cancelled = false;
    bridge
      .getGameAssets(objectId, shop as GameShop)
      .then((result) => {
        if (cancelled || !result) return;
        setAssets({
          shop,
          objectId,
          title: result.title,
          coverImageUrl: result.coverImageUrl,
          heroImageUrl: result.libraryHeroImageUrl,
        });
      })
      .catch(() => {
        if (!cancelled) setAssets(null);
      });

    return () => {
      cancelled = true;
    };
  }, [objectId, shop]);

  return assets?.shop === shop && assets.objectId === objectId ? assets : null;
}
