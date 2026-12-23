import { useCallback, useState } from "react";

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
