import { env } from "@renderer/platform/env";

import { deviceProperties } from "./device";
import { errorCode, isConnectivity } from "./error-code";
import {
  type ErrorKind,
  exceptionProperties,
  type Place,
  placeName,
  placesInStack,
  placesOfError,
  placesOfErrorEvent,
} from "./errors";
import {
  add,
  addSummary,
  type AnalyticsEvent,
  type AnalyticsEvents,
  emptySummary,
  isEmptySummary,
} from "./events";
import { type InputName, type ScreenName, toButtonName } from "./names";
import { screenOf } from "./screens";
import { type BatchEvent, sendBatch } from "./sender";
import { EVERYBODY, fetchSampling, type Sampling } from "./settings";
import {
  addPending,
  type AnalyticsState,
  BUCKETS_PER_PERCENT,
  clearPending,
  clearState,
  openState,
  readState,
  writeState,
} from "./state";

/**
 * Usage analytics, the same events as the desktop app's. Analytics never gets in the way: every entry point swallows its
 * failures, and where it is off (development, staging, opted out, not
 * sampled) it does nothing and no click listener exists.
 */
const HOST = "app.hydralauncher.gg";
const DEBUG_KEY = "hydra-analytics-debug";

type Kind = "events" | "details" | "errors" | "loggedErrors";

/**
 * Single screens and clicks, and logged errors, stop below the cap: the other
 * events and uncaught errors keep the rest of the day's room.
 */
const MAX_PER_DAY: Record<Kind, number> = {
  events: 60,
  details: 40,
  errors: 10,
  loggedErrors: 5,
};
/** For the accounts on the remote list. */
const MAX_PER_DAY_LISTED: Record<Kind, number> = {
  events: 500,
  details: 400,
  errors: 50,
  loggedErrors: 25,
};
/** Kept until the remote settings are known. */
const MAX_WAITING = 20;
/** Detail events leave in batches; every other event leaves at once. */
const DETAIL_BATCH_SIZE = 20;
const SETTINGS_MAX_AGE_MS = 24 * 60 * 60 * 1000;
const SESSION_GAP_MS = 30 * 60 * 1000;
/** A tab in use says so this often, so that its session goes on. */
const SEEN_EVERY_MS = 5 * 60 * 1000;
const SUMMARY_SECONDS = 8 * 60 * 60;
/** Longer without a click or a new screen is time away from the app. */
const MAX_IDLE_SECONDS = 10 * 60;
const MS_PER_SECOND = 1000;

const LANGUAGE_PATTERN = /^[a-z]{2,3}$/;

/** The public user id as the API gives it. Never an email. */
const USER_ID_PATTERN = /^[A-Za-z0-9_-]{1,200}$/;

const readDebugFlag = () => {
  try {
    return localStorage.getItem(DEBUG_KEY) === "1";
  } catch {
    return false;
  }
};

/** Prints events instead of sending them, in any build. */
const isDebug = readDebugFlag();

const canSend =
  import.meta.env.PROD &&
  location.origin === `https://${HOST}` &&
  env.posthogToken !== "" &&
  env.analyticsConfigUrl !== "";

/** Whether there is anything to switch off in Settings. */
export const isAnalyticsAvailable = isDebug || canSend;

let isStarted = false;
let isOptedOut = false;
let getUserId: () => string | undefined = () => undefined;

// "waiting" until the remote settings are known: what happens then is kept.
let phase: "off" | "waiting" | "on" = isAnalyticsAvailable ? "waiting" : "off";
let waiting: (() => void)[] = [];
// Every stop and start makes the settings still on their way stale.
let generation = 0;
let settingsReadAt = 0;
/** Who was signed in when the settings were read: the counts are theirs. */
let settingsUserId: string | null = null;
/** The bucket this tab started with. Another one: switched off in between. */
let bucket = -1;

let sendsUsage = false;
let sendsErrors = false;
let sendsDetail = false;
let isListed = false;

let queue: BatchEvent[] = [];

let summary = emptySummary();
/** Seconds already moved from `summary` to the stored, unsent summary. */
let pendingSeconds = 0;
let screen: ScreenName | null = null;
let view: string | null = null;
/** When the screen time was last added up; null while the tab is hidden. */
let countedAt: number | null = null;
let firstScreenMs: number | null = null;
let isNewSession = false;
let seenAt = 0;

const quietly = (task: () => void) => {
  try {
    task();
  } catch {
    // Analytics never gets in the way.
  }
};

const dayOf = (time: number) => new Date(time).toISOString().slice(0, 10);

/** This tab's state; null once any tab was switched off. */
const ownState = () => {
  const state = readState();
  return state?.bucket === bucket ? state : null;
};

/** The signed-in user. A sign-out in another tab counts here at once. */
const currentUserId = (state = readState()): string | null => {
  const id = getUserId();
  return id && USER_ID_PATTERN.test(id) && id !== state?.signedOutAs
    ? id
    : null;
};

/** Runs a task now, or once the settings are known. */
const whenOn = (task: () => void) => {
  if (phase === "off") return;
  if (phase === "waiting") {
    if (waiting.length < MAX_WAITING) waiting.push(task);
    return;
  }
  quietly(() => {
    // The list's entries end with a day (UTC).
    const isStale =
      Date.now() - settingsReadAt > SETTINGS_MAX_AGE_MS ||
      (isListed && dayOf(Date.now()) !== dayOf(settingsReadAt));
    // Another account: it may be on the list, or the last one was.
    const isOtherAccount = currentUserId() !== settingsUserId;
    if (!isStale && !isOtherAccount) {
      task();
      return;
    }
    if (isOtherAccount && sendsUsage) {
      storeCounts();
      if (!isStale) {
        sendSummary();
        flush();
      }
    }
    phase = "waiting";
    waiting.push(task);
    readSettings();
  });
};

/* Sending */

const flush = () => {
  if (queue.length === 0) return;
  const batch = queue;
  queue = [];
  if (!ownState()) return;

  if (isDebug) {
    for (const event of batch) {
      console.info("[analytics]", event.event, event);
    }
    return;
  }
  sendBatch(batch);
};

/** The page's language can be any text: i18next takes it from the URL. */
const locale = () => {
  const language = document.documentElement.lang.split("-")[0];
  return LANGUAGE_PATTERN.test(language) ? language : "en";
};

interface Identity {
  distinctId: string;
  isAnonymous: boolean;
}

const toBatchEvent = (
  name: string,
  { distinctId, isAnonymous }: Identity,
  timestamp: string,
  properties: object | undefined,
  uuid: string = crypto.randomUUID()
): BatchEvent => ({
  event: name,
  distinct_id: distinctId,
  timestamp,
  uuid,
  properties: {
    ...properties,
    ...deviceProperties(),
    app: "web",
    environment: "production",
    platform: "web",
    locale: locale(),
    app_version: env.build || env.version,
    ...(isAnonymous && { $process_person_profile: false }),
  },
});

const maxPerDay = (kind: Kind) =>
  (isListed ? MAX_PER_DAY_LISTED : MAX_PER_DAY)[kind];

/** Counts one event of today; false once the day is full. */
const takeFromToday = (state: AnalyticsState, kind: Kind) => {
  const today = dayOf(Date.now());
  if (state.day !== today) {
    state.day = today;
    state.events = 0;
    state.errors = 0;
  }
  const count = kind === "events" || kind === "details" ? "events" : "errors";
  const used = state[count] ?? 0;
  if (used >= maxPerDay(kind) && !isDebug) return false;
  state[count] = used + 1;
  return true;
};

/** Moves this browser to the signed-in user, or to a new anonymous id. */
const followUser = (
  state: AnalyticsState,
  userId: string | null,
  timestamp: string
): BatchEvent[] => {
  // Signed out, or another user: the old anonymous id belongs to the old one.
  if (state.identifiedAs && state.identifiedAs !== userId) {
    delete state.identifiedAs;
    delete state.anonymousId;
  }
  state.anonymousId ??= crypto.randomUUID();

  if (
    !userId ||
    state.identifiedAs === userId ||
    !sendsUsage ||
    !takeFromToday(state, "events")
  ) {
    return [];
  }
  state.identifiedAs = userId;
  return [
    toBatchEvent(
      "$identify",
      { distinctId: userId, isAnonymous: false },
      timestamp,
      { $anon_distinct_id: state.anonymousId }
    ),
  ];
};

const identityOf = (state: AnalyticsState, userId: string | null): Identity => {
  if (userId) return { distinctId: userId, isAnonymous: false };
  state.anonymousId ??= crypto.randomUUID();
  return { distinctId: state.anonymousId, isAnonymous: true };
};

const deliver = (
  kind: Kind,
  name: string,
  timestamp: string,
  properties: object | undefined,
  state = ownState(),
  userId = currentUserId(state),
  uuid?: string
) => {
  // Another tab opted out.
  if (!state) return;
  const events =
    userId === currentUserId(state) ? followUser(state, userId, timestamp) : [];
  const identity = identityOf(state, userId);
  if (takeFromToday(state, kind)) {
    events.push(toBatchEvent(name, identity, timestamp, properties, uuid));
  }
  if (writeState(state)) queue.push(...events);
};

const deliverNow: typeof deliver = (...args) => {
  deliver(...args);
  flush();
};

const deliverDetail = <Event extends "$screen" | "ui_click">(
  name: Event,
  properties: AnalyticsEvents[Event]
) => {
  deliver("details", name, new Date().toISOString(), properties);
  if (isDebug || queue.length >= DETAIL_BATCH_SIZE) flush();
};

/* Counting */

/** Adds the time since the last call to the screen it was spent on. */
const countTime = () => {
  if (countedAt === null) return;
  const now = performance.now();
  const seconds = Math.min((now - countedAt) / MS_PER_SECOND, MAX_IDLE_SECONDS);
  countedAt = now;
  summary.duration_s += seconds;
  if (screen) add(summary.screen_seconds, screen, seconds);
};

const roundSeconds = (seconds: number) => Math.round(seconds * 10) / 10;

/** Moves the counts to localStorage, where every tab's counts add up. */
const storeCounts = () => {
  countTime();
  if (!isEmptySummary(summary)) {
    const left = ownState();
    // Counted for another account, by this tab or another one.
    if (left?.pending && (left.pendingFor ?? null) !== settingsUserId) {
      sendSummary();
    }
  }
  const state = ownState();
  if (!state) return;
  state.lastSeen = seenAt = Date.now();
  if (!isEmptySummary(summary)) {
    addPending(state, summary);
    state.pendingFor = settingsUserId ?? undefined;
  }
  if (!writeState(state)) return;
  summary = emptySummary();
  pendingSeconds = state.pending?.duration_s ?? 0;
};

const sendSummary = () => {
  const state = ownState();
  if (!state?.pending) return;
  const counts = emptySummary();
  addSummary(counts, state.pending);
  const userId = state.pendingFor ?? null;
  const uuid = state.pendingId;
  clearPending(state);
  pendingSeconds = 0;

  counts.duration_s = roundSeconds(counts.duration_s);
  const seconds: Partial<Record<string, number>> = counts.screen_seconds;
  for (const name of Object.keys(seconds)) {
    seconds[name] = roundSeconds(seconds[name] ?? 0);
  }
  deliverNow(
    "events",
    "ui_summary",
    new Date().toISOString(),
    counts,
    state,
    userId,
    uuid
  );
};

const sendFullSummary = () => {
  if (pendingSeconds + summary.duration_s < SUMMARY_SECONDS) return;
  storeCounts();
  sendSummary();
};

/** This tab is in use: another one that opens goes on with its session. */
const markSeen = () => {
  if (Date.now() - seenAt < SEEN_EVERY_MS) return;
  const state = ownState();
  if (!state) return;
  state.lastSeen = seenAt = Date.now();
  writeState(state);
};

const countScreen = () => {
  if (!screen || !sendsUsage) return;
  markSeen();
  add(summary.screens, screen, 1);
  if (sendsDetail) deliverDetail("$screen", { $screen_name: screen });
  sendFullSummary();
};

const countClick = (event: MouseEvent) => {
  const element = event.target instanceof Element ? event.target : null;
  const value = element?.closest("[data-track]")?.getAttribute("data-track");
  if (!value || !screen) return;

  const button = toButtonName(value);
  // Enter and Space on a button click it with no click count.
  const input: InputName =
    event.isTrusted && event.detail === 0 ? "keyboard" : "mouse";

  markSeen();
  countTime();
  add(summary.clicks, `${screen}:${button}`, 1);
  add(summary.input, input, 1);
  if (sendsDetail) deliverDetail("ui_click", { screen, button, input });
  sendFullSummary();
};

const onClick = (event: MouseEvent) => whenOn(() => countClick(event));

/** Starts a new session when no tab was on screen for a while. */
const renewSession = (state: AnalyticsState) => {
  const isNew = Date.now() - (state.lastSeen ?? 0) > SESSION_GAP_MS;
  state.lastSeen = seenAt = Date.now();
  if (isNew) state.places = [];
  writeState(state);
  return isNew;
};

const onVisibilityChange = () =>
  quietly(() => {
    if (document.visibilityState === "hidden") {
      storeCounts();
      countedAt = null;
      flush();
    } else {
      const state = ownState();
      if (state && renewSession(state)) whenOn(sendSummary);
      countedAt = performance.now();
    }
  });

// A closing page only stores its counts: a reload closes one too, and each
// would cost a summary. They leave when the next session starts.
const onPageHide = () =>
  quietly(() => {
    storeCounts();
    flush();
  });

const startCounting = () => {
  summary = emptySummary();
  countedAt = document.visibilityState === "visible" ? performance.now() : null;
  document.addEventListener("click", onClick, true);
  document.addEventListener("visibilitychange", onVisibilityChange);
  window.addEventListener("pagehide", onPageHide);
};

const stopCounting = () => {
  document.removeEventListener("click", onClick, true);
  document.removeEventListener("visibilitychange", onVisibilityChange);
  window.removeEventListener("pagehide", onPageHide);
  summary = emptySummary();
  pendingSeconds = 0;
  countedAt = null;
};

/* Starting and stopping */

const applySampling = (sampling: Sampling | null) => {
  const state = ownState();
  if (!state) {
    halt();
    return;
  }
  if (currentUserId(state) !== settingsUserId) {
    // The list was checked for another account, and what waits is theirs.
    if (settingsUserId) waiting = [];
    readSettings();
    return;
  }
  const isSampled = (percent = 0) =>
    state.bucket < percent * BUCKETS_PER_PERCENT;
  const countedBefore = sendsUsage;

  sendsUsage = isSampled(sampling?.usage);
  sendsErrors = isSampled(sampling?.errors);
  sendsDetail = sendsUsage && isSampled(sampling?.detail);
  isListed = sampling?.isListed ?? false;
  phase = "on";

  if (sendsUsage && !countedBefore) {
    startCounting();
    if (isNewSession) {
      // What a tab of the last session left behind.
      sendSummary();
      track("app_start", {
        start_ms: Math.round(firstScreenMs ?? performance.now()),
      });
    }
    quietly(countScreen);
  }
  isNewSession = false;
  if (!sendsUsage) {
    queue = [];
    if (sampling) {
      clearPending(state);
      writeState(state);
    } else if (countedBefore) {
      // Not known: the counts stay for the next time.
      storeCounts();
    }
    stopCounting();
  }

  const tasks = waiting;
  waiting = [];
  tasks.forEach(quietly);
};

const readSettings = () => {
  settingsReadAt = Date.now();
  settingsUserId = currentUserId();
  const current = ++generation;
  const sampling = isDebug
    ? Promise.resolve(EVERYBODY)
    : fetchSampling(settingsUserId);
  sampling
    .catch(() => null)
    .then((value) => {
      if (current === generation) quietly(() => applySampling(value));
    });
};

const start = (isPageLoad: boolean) => {
  const state = openState();
  if (!state) {
    stop();
    return;
  }
  bucket = state.bucket;
  isNewSession = renewSession(state) && isPageLoad;
  phase = "waiting";
  readSettings();
};

/** Stops this tab. */
const halt = () => {
  generation += 1;
  phase = "off";
  waiting = [];
  queue = [];
  sendsUsage = false;
  sendsErrors = false;
  sendsDetail = false;
  isListed = false;
  stopCounting();
};

/** Switched off: stops and forgets. Other tabs notice that it is gone. */
const stop = () => {
  halt();
  clearState();
};

/** Called once, when the user and their preferences are known. */
export const startAnalytics = (options: {
  optedOut: boolean;
  getUserId: () => string | undefined;
}) => {
  if (!isStarted) isOptedOut = options.optedOut;
  if (!isAnalyticsAvailable || isStarted) return;
  isStarted = true;
  getUserId = options.getUserId;
  quietly(() => {
    window.addEventListener("storage", () => {
      if (phase !== "off" && !ownState()) halt();
    });
    if (options.optedOut) stop();
    else start(true);
  });
};

/** The switch in Settings > General. Off stops at once and forgets. */
export const setUsageAnalytics = (isOn: boolean) => {
  isOptedOut = !isOn;
  if (!isAnalyticsAvailable || !isStarted) return;
  quietly(() => {
    if (!isOn) stop();
    else if (phase === "off") start(false);
  });
};

/** Switched off, here or in another tab. Pages that open next must know. */
export const isUsageDataOff = () =>
  isOptedOut || (isAnalyticsAvailable && isStarted && !ownState());

/** The session ended here: no other tab may go on as this user. */
export const noteSignedOut = (userId: string) => {
  if (!isAnalyticsAvailable) return;
  quietly(() => {
    const state = readState();
    if (!state) return;
    state.signedOutAs = userId;
    if (state.identifiedAs === userId) {
      delete state.identifiedAs;
      delete state.anonymousId;
    }
    writeState(state);
  });
};

/** The server confirmed that this user is signed in. */
export const noteSignedIn = (userId: string) => {
  if (!isAnalyticsAvailable) return;
  quietly(() => {
    const state = readState();
    if (state?.signedOutAs !== userId) return;
    delete state.signedOutAs;
    writeState(state);
  });
};

/* What the app reports */

export const track = <Event extends AnalyticsEvent>(
  name: Event,
  ...[properties]: AnalyticsEvents[Event] extends undefined
    ? []
    : [AnalyticsEvents[Event]]
) => {
  if (phase === "off") return;
  const timestamp = new Date().toISOString();
  whenOn(() => {
    if (!sendsUsage) return;
    if (name === "sign_out") {
      // What was counted is this user's.
      storeCounts();
      sendSummary();
    }
    deliverNow("events", name, timestamp, properties);
  });
};

/** The router moved. Only the screen's name is kept. */
export const showScreen = (pathname: string) => {
  if (!isAnalyticsAvailable) return;
  quietly(() => {
    const next = screenOf(pathname);
    if (!next || (next.name === screen && next.view === view)) return;
    countTime();
    screen = next.name;
    view = next.view;
    firstScreenMs ??= performance.now();
    // Not through whenOn: the screen of the moment is counted on start.
    if (phase === "on" || sendsUsage) whenOn(countScreen);
  });
};

const reportPlaces = (kind: ErrorKind, places: Place[], values: unknown[]) => {
  if (places.length === 0) return;
  const timestamp = new Date().toISOString();
  const code = errorCode(values);
  whenOn(() => {
    if (!sendsErrors) return;
    const state = ownState();
    if (!state) return;
    // Once for each place and code. A lost connection fails every request
    // at once, each from its own place: those count once for each code,
    // wherever they happen.
    const name =
      code && isConnectivity(code)
        ? code
        : code
          ? `${placeName(places[0])} ${code}`
          : placeName(places[0]);
    const seen = state.places ?? [];
    if (seen.includes(name) || seen.length >= maxPerDay("errors")) return;
    state.places = [...seen, name];
    const properties = exceptionProperties(kind, places, code);
    deliverNow(
      kind === "LoggedError" ? "loggedErrors" : "errors",
      "$exception",
      timestamp,
      properties,
      state
    );
  });
};

/** Whether errors go nowhere, so that no stack is taken for nothing. */
export const ignoresErrors = () =>
  phase === "off" || (phase === "on" && !sendsErrors);

export const reportUncaughtError = (event: ErrorEvent) => {
  if (ignoresErrors()) return;
  quietly(() =>
    reportPlaces("UncaughtError", placesOfErrorEvent(event), [
      event.error,
      event.message,
    ])
  );
};

export const reportUnhandledRejection = (reason: unknown) => {
  if (ignoresErrors()) return;
  quietly(() =>
    reportPlaces("UnhandledRejection", placesOfError(reason), [reason])
  );
};

export const reportRenderError = (error: unknown) => {
  if (ignoresErrors()) return;
  quietly(() => reportPlaces("RenderError", placesOfError(error), [error]));
};

/**
 * Takes the stack of the logger's own function (the place is its caller) and
 * what was logged, which is only read for a code.
 */
export const reportLoggedError = (
  stack: string | undefined,
  values: unknown[] = []
) => {
  if (ignoresErrors()) return;
  quietly(() =>
    reportPlaces("LoggedError", placesInStack(stack).slice(1, 2), values)
  );
};
