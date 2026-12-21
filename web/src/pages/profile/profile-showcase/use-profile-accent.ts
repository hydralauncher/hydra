import { useEffect, useState } from "react";
import {
  DEFAULT_HIGHLIGHT_COLOR,
  isHexColor,
} from "../profile-widgets/layout/layout-document";
import {
  loadOverview,
  peekOverview,
} from "../profile-widgets/layout/overview-api";

const accentOf = (highlightColor: string | null) =>
  isHexColor(highlightColor) ? highlightColor : DEFAULT_HIGHLIGHT_COLOR;

export function useProfileAccent(userId: string | undefined) {
  const [accent, setAccent] = useState<string | null>(() => {
    const peeked = userId ? peekOverview(userId) : null;
    return peeked ? accentOf(peeked.highlightColor) : null;
  });

  useEffect(() => {
    if (!userId) {
      setAccent(null);
      return undefined;
    }
    const peeked = peekOverview(userId);
    setAccent(peeked ? accentOf(peeked.highlightColor) : null);
    let cancelled = false;
    loadOverview(userId)
      .then((overview) => {
        if (cancelled) return;
        setAccent((current) => current ?? accentOf(overview.highlightColor));
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [userId]);

  return [accent, setAccent] as const;
}
