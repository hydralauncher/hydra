import { useCallback, useState } from "react";

export type TrayPanelKind = "library" | "widget" | null;

export function useSelection() {
  const [ids, setIds] = useState<string[]>([]);
  const [panel, setPanel] = useState<TrayPanelKind>(null);

  const select = useCallback((id: string) => {
    setIds([id]);
    setPanel("widget");
  }, []);

  const setMany = useCallback((next: string[]) => {
    const unique = Array.from(new Set(next));
    setIds(unique);
    if (unique.length === 1) setPanel("widget");
    else if (unique.length === 0)
      setPanel((p) => (p === "widget" ? "library" : p));
  }, []);

  const toggle = useCallback(
    (id: string) =>
      setIds((current) => {
        const next = current.includes(id)
          ? current.filter((x) => x !== id)
          : [...current, id];
        setPanel(next.length ? "widget" : "library");
        return next;
      }),
    []
  );

  const deselect = useCallback(() => {
    setIds([]);
    setPanel("library");
  }, []);

  const reset = useCallback(() => {
    setIds([]);
    setPanel(null);
  }, []);

  return {
    ids,
    panel,
    setPanel,
    setIds,
    select,
    setMany,
    toggle,
    deselect,
    reset,
  };
}
