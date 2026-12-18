import { useEffect, useState } from "react";
import { DEFAULT_HIGHLIGHT_COLOR } from "../profile-widgets/layout/layout-document";
import { layoutStore } from "../profile-widgets/layout/api-layout-store";

export function useProfileAccent(userId: string | undefined) {
  const [accent, setAccent] = useState<string | null>(null);

  useEffect(() => {
    setAccent(null);
    if (!userId) return undefined;
    let cancelled = false;
    layoutStore
      .load(userId)
      .then((stored) => {
        if (cancelled) return;
        setAccent(
          (current) =>
            current ?? stored?.highlightColor ?? DEFAULT_HIGHLIGHT_COLOR
        );
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [userId]);

  return [accent, setAccent] as const;
}
