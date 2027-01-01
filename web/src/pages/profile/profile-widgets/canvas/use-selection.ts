import { useCallback, useState } from "react";
import type { LayoutWidget } from "../layout/layout-document";

export type TrayPanelKind = "library" | "widget" | null;

interface Tray {
  panel: TrayPanelKind;
  /** What the widget panel covers, and what comes back when it is left. */
  behind: Exclude<TrayPanelKind, "widget">;
}

const CLOSED: Tray = { panel: null, behind: null };

const openWidget = ({ panel, behind }: Tray): Tray => ({
  panel: "widget",
  behind: panel === "widget" ? behind : panel,
});

const leaveWidget = (tray: Tray): Tray =>
  tray.panel === "widget" ? { ...tray, panel: tray.behind } : tray;

export type TrayVariant =
  "library" | "settings" | "multi" | "avatar" | "banner";

export interface TrayContent {
  variant: TrayVariant | null;
  chosen: LayoutWidget[];
}

export function trayContent(
  { ids, panel }: { ids: readonly string[]; panel: TrayPanelKind },
  widgets: readonly LayoutWidget[]
): TrayContent {
  const chosen = ids
    .map((id) => widgets.find((widget) => widget.id === id))
    .filter((widget): widget is LayoutWidget => Boolean(widget));
  if (chosen.length > 1) return { variant: "multi", chosen };
  if (panel === "widget" && chosen.length === 1) {
    return { variant: "settings", chosen };
  }
  return { variant: panel === "library" ? "library" : null, chosen };
}

export function useSelection() {
  const [ids, setIds] = useState<string[]>([]);
  const [tray, setTray] = useState<Tray>(CLOSED);

  const setPanel = useCallback(
    (panel: Exclude<TrayPanelKind, "widget">) =>
      setTray({ panel, behind: panel }),
    []
  );

  const select = useCallback((id: string) => {
    setIds([id]);
    setTray(openWidget);
  }, []);

  const setMany = useCallback((next: string[]) => {
    const unique = Array.from(new Set(next));
    setIds(unique);
    if (unique.length === 1) setTray(openWidget);
    else if (unique.length === 0) setTray(leaveWidget);
  }, []);

  const toggle = useCallback(
    (id: string) =>
      setIds((current) => {
        const next = current.includes(id)
          ? current.filter((x) => x !== id)
          : [...current, id];
        setTray(next.length ? openWidget : leaveWidget);
        return next;
      }),
    []
  );

  const deselect = useCallback(() => {
    setIds([]);
    setTray(leaveWidget);
  }, []);

  const reset = useCallback(() => {
    setIds([]);
    setTray(CLOSED);
  }, []);

  return {
    ids,
    panel: tray.panel,
    behind: tray.behind,
    setPanel,
    setIds,
    select,
    setMany,
    toggle,
    deselect,
    reset,
  };
}
