import { addSummary, emptySummary, type UiSummary } from "./events";

const STORAGE_KEY = "hydra-analytics";
const BUCKETS = 10_000;
/** Of the buckets above. */
export const BUCKETS_PER_PERCENT = 100;

/** What this browser keeps between visits. Shared by its tabs. */
export interface AnalyticsState {
  /** Drawn once, 0 to 9999: decides the sampling. Never sent. */
  bucket: number;
  anonymousId?: string;
  /** The user this browser's events already belong to. */
  identifiedAs?: string;
  /** Signed out here: a tab that still shows this user is signed out too. */
  signedOutAs?: string;
  /** The day (UTC) of the two counts below. */
  day?: string;
  events?: number;
  errors?: number;
  /** When a tab was last on screen: a long gap starts a new session. */
  lastSeen?: number;
  /** The places in the code whose error this session already sent. */
  places?: string[];
  /** Counted, not sent yet. */
  pending?: UiSummary;
  /** Whose `pending` is; missing when signed out. */
  pendingFor?: string;
  /** The event id of `pending`: two tabs that send it at once count once. */
  pendingId?: string;
}

const isState = (value: unknown): value is AnalyticsState => {
  const bucket = (value as AnalyticsState | null)?.bucket;
  return Number.isInteger(bucket) && bucket! >= 0 && bucket! < BUCKETS;
};

/** Null when there is none: opted out (in any tab), or storage is blocked. */
export const readState = (): AnalyticsState | null => {
  try {
    const state: unknown = JSON.parse(
      localStorage.getItem(STORAGE_KEY) ?? "null"
    );
    return isState(state) ? state : null;
  } catch {
    return null;
  }
};

/** False when storage is full or blocked. Nothing may be sent then: the daily
 * limits would not count it. */
export const writeState = (state: AnalyticsState) => {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
    return true;
  } catch {
    return false;
  }
};

/** Reads the state, drawing the bucket the first time. */
export const openState = (): AnalyticsState | null => {
  const stored = readState();
  if (stored) return stored;

  const [random] = crypto.getRandomValues(new Uint32Array(1));
  writeState({ bucket: random % BUCKETS });
  // Null when the browser did not keep it. Without a bucket that stays,
  // nothing can be sampled or capped.
  return readState();
};

export const clearState = () => {
  try {
    localStorage.removeItem(STORAGE_KEY);
  } catch {
    // Storage is blocked, so there is nothing to remove.
  }
};

export const addPending = (state: AnalyticsState, summary: UiSummary) => {
  const pending = emptySummary();
  if (state.pending) addSummary(pending, state.pending);
  addSummary(pending, summary);
  state.pending = pending;
  state.pendingId ??= crypto.randomUUID();
};

export const clearPending = (state: AnalyticsState) => {
  delete state.pending;
  delete state.pendingFor;
  delete state.pendingId;
};
