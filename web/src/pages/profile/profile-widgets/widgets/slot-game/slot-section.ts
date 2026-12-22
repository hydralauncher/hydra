export type SlotState = "ok" | "no-stats" | "unlock-all" | "hidden";

export interface SlotSection {
  state: SlotState;
  slot: number | null;
  assetsBaseUrl: string;
  data: Record<string, unknown> | null;
}

type Raw = Record<string, unknown>;

export const isRecord = (value: unknown): value is Raw =>
  Boolean(value) && typeof value === "object" && !Array.isArray(value);

const STATES = new Set<SlotState>(["ok", "no-stats", "unlock-all", "hidden"]);

export const readSlotSection = (value: unknown): SlotSection | null => {
  if (!isRecord(value)) return null;
  const state = value.state as SlotState;
  if (!STATES.has(state)) return null;
  const slot = value.slot;
  const data = isRecord(value.data) ? value.data : null;
  const base = value.assetsBaseUrl;
  return {
    state: state === "ok" && !data ? "no-stats" : state,
    slot: typeof slot === "number" && slot > 0 ? slot : null,
    assetsBaseUrl: typeof base === "string" ? base : "",
    data: state === "ok" ? data : null,
  };
};
