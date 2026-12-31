import { toaster } from "@decky/api";
import { Router } from "@decky/ui";
import type { AppLifetimeNotification } from "@decky/ui/dist/globals/steam-client/GameSessions";
import {
  endSession,
  getAccount,
  getGame,
  getRecents,
  getSaveLocations,
  getSessionFiles,
  getSessionsStartedAt,
  getShortcut,
  getStatus,
  logProblem,
  resumeSession,
  startSession,
  sweep,
  syncLibrary,
  type Cloud,
  type Game,
  type SessionStart,
  type ShortcutInfo,
} from "./backend";
import { iconUrl } from "./format";
import { findGame, needsFolder, useStore, type PendingShortcut } from "./store";
import { isShortcut, launchedAt, shortcutExecutable, steamApp, type SteamApp } from "./steam";
import { toasted, type Toast } from "./usage";

/** `kind` names the toast in the usage data. */
export function notify(kind: Toast, body: string, game?: Game | null, title = "Hydra") {
  toasted(kind);
  const icon = game ? iconUrl(game) : null;
  toaster.toast({
    title,
    body,
    logo: icon ? <img src={icon} style={{ width: "100%", height: "100%", objectFit: "cover" }} /> : undefined,
  });
}

function needsPlayer(cloud: Cloud | null | undefined): boolean {
  return !!cloud?.available && (cloud.state === "conflict" || cloud.state === "remote-ahead");
}

/** The plugin can't work any more (the account signed out, …). */
function blockOn(error: string) {
  if (error === "signed_out" || error === "launcher_missing") {
    useStore.getState().setStatus(null, error);
  }
}

export async function refreshRecents() {
  const recents = await getRecents();
  if (recents.ok) useStore.getState().setRecents(recents.data);
}

/** The account as it is now. Another one signed in on the desktop: everything loads again. */
export async function refreshAccount() {
  const answer = await getAccount();
  if (!answer.ok) {
    blockOn(answer.error);
    return;
  }
  const { status, setAccount, clearAccount } = useStore.getState();
  if (!status || status.id === answer.data.id) {
    setAccount(answer.data);
    return;
  }
  // The backend answers in order: nothing asked for the other account comes after this.
  clearAccount();
  await boot();
}

/** A game's save folders, and for a custom game without one, what its last session wrote. */
export async function loadSaves(key: string) {
  const answer = await getSaveLocations(key);
  if (!answer.ok) return answer;
  useStore.getState().setSaves(key, answer.data);
  if (needsFolder(useStore.getState(), key)) await loadSessionFiles(key);
  return answer;
}

export async function loadSessionFiles(key: string) {
  const files = await getSessionFiles(key);
  if (files.ok) useStore.getState().setSessionFiles(key, files.data);
}

/** A problem with a running game, for the plugin's log. */
function report(name: string, id: string | number, problem: string, message?: string) {
  const line = [`${name} (${id})`, problem, message].filter(Boolean).join(": ");
  console.error("Hydra:", line);
  void logProblem(line).catch(() => undefined);
}

/** What the backend knows of a running shortcut, by its executable in Steam. */
async function lookUpShortcut(app: SteamApp): Promise<{ executable: string; info: ShortcutInfo } | null> {
  const executable = await shortcutExecutable(app.appid);
  if (!executable) {
    report(app.display_name, app.appid, "Steam gave no executable for the shortcut");
    return null;
  }
  const answer = await getShortcut(String(app.appid), executable, app.display_name);
  if (!answer.ok) {
    blockOn(answer.error);
    report(app.display_name, app.appid, `shortcut lookup failed (${answer.error})`, answer.message);
    return null;
  }
  useStore.getState().setShortcut(String(app.appid), answer.data.game?.key ?? null);
  return { executable, info: answer.data };
}

/** The game behind a Steam app id: the app id itself, or a shortcut's game. */
export function keyOf(appId: string): string | null {
  const { shortcuts } = useStore.getState();
  return appId in shortcuts ? shortcuts[appId] : appId;
}

/** The games Steam runs now, Steam games and shortcuts. */
function runningApps(): SteamApp[] {
  const listed = (Router as unknown as { RunningApps?: SteamApp[] }).RunningApps ?? [];
  return listed.map((app) => steamApp(app.appid)).filter((app): app is SteamApp => !!app);
}

/** Until [`boot`]'s look at the running games is done. */
let booting = true;

/**
 * Saved sessions of a game that may still run: a running shortcut's lookup
 * failed, so its game isn't known. The game's next start claims its session.
 */
const unclaimed = new Set<string>();

/** The account, the library and the saves, when the plugin loads. */
export async function boot() {
  booting = true;
  const { setStatus } = useStore.getState();
  const status = await getStatus();
  if (!status.ok) {
    setStatus(null, status.error);
    return;
  }
  setStatus(status.data, null);
  await refreshRecents();

  // Games that were running before the plugin loaded, and sessions whose
  // game closed while it wasn't.
  const running = new Map<string, { title: string; shortcut: boolean; launched: number | null }>();
  let lookupFailed = false;
  for (const app of runningApps()) {
    const launched = launchedAt(app);
    if (!isShortcut(app)) {
      running.set(String(app.appid), { title: app.display_name, shortcut: false, launched });
      continue;
    }
    const found = await lookUpShortcut(app);
    if (!found) {
      lookupFailed = true;
      continue;
    }
    if (found.info.game) {
      const title = found.info.game.title ?? app.display_name;
      running.set(found.info.game.key, { title, shortcut: true, launched });
    } else {
      offer(app, found.executable, found.info, launched ?? Date.now());
    }
  }
  const tracked = await getSessionsStartedAt();
  for (const key of status.data.running) {
    if (running.has(key)) continue;
    if (!lookupFailed) {
      await gameClosed(key);
      continue;
    }
    unclaimed.add(key);
    if (tracked[key]) await trackSession(key, tracked[key], !status.data.notCounting.includes(key));
  }
  for (const [key, { title, shortcut, launched }] of running) {
    const counts = !status.data.notCounting.includes(key);
    if (tracked[key]) {
      await trackSession(key, tracked[key], counts);
    } else if (status.data.running.includes(key)) {
      await resumeSession(key);
      await trackSession(key, Date.now(), counts);
    } else {
      await gameStarted(key, title, shortcut, launched);
    }
  }
  booting = false;
  // the unknown game can have closed meanwhile
  closeUnclaimed();

  await syncLibrary();
  await refreshRecents();
  await sweepSaves();
}

/** Shows a session the backend already has. */
async function trackSession(key: string, startedAt: number, counts: boolean) {
  const store = useStore.getState();
  let game = findGame(store, key);
  if (!game) {
    // not among the recents: a session that counts no playtime leaves the last played date
    const answer = await getGame(key);
    if (answer.ok) {
      game = answer.data;
      store.putGame({ ...game, running: true });
    }
  }
  // the playtime has the session's time until now
  const elapsed = counts ? Math.max(0, Date.now() - startedAt) : 0;
  store.startSession(key, {
    startedAt,
    playTimeAtStart: Math.max(0, (game?.playTimeInMilliseconds ?? 0) - elapsed),
    counts,
  });
}

/** While no game runs, saves made elsewhere are put in place. */
async function sweepSaves() {
  const { sessions, pending } = useStore.getState();
  if (Object.keys(sessions).length > 0 || Object.keys(pending).length > 0 || unclaimed.size > 0) return;
  const changes = await sweep();
  if (!changes.ok) return;
  for (const { game, cloud } of changes.data) {
    useStore.getState().putGame(game);
    const title = game.title ?? "A game";
    if (cloud.state === "conflict") notify("save_conflict", `${title}: save conflict. Choose the save to keep.`, game);
    else notify("save_restored", `${title}: save restored from the cloud.`, game);
  }
}

/** A running shortcut that isn't in the library waits in the panel for the player. */
function offer(app: SteamApp, executable: string, info: ShortcutInfo, startedAt: number) {
  useStore.getState().setPending(String(app.appid), {
    shortcutId: String(app.appid),
    name: app.display_name,
    executable,
    startedAt,
    info,
  });
}

/** `launched`: when the game started, if before now (it ran before the plugin followed it). */
async function gameStarted(key: string, title: string, shortcut: boolean, launched: number | null = null) {
  const started = await startSession(key, title, shortcut, launched ?? 0);
  if (!started.ok) {
    blockOn(started.error);
    report(title, key, `session start failed (${started.error})`, started.message);
    return;
  }
  unclaimed.delete(key);
  if (!started.data) return;
  const { game, added, cloud, countsPlaytime } = started.data;
  const store = useStore.getState();
  const now = Date.now();
  // the backend counted the time played until now
  const elapsed = countsPlaytime && launched ? Math.max(0, now - launched) : 0;
  store.putGame({ ...game, running: true });
  store.startSession(key, {
    startedAt: launched ?? now,
    playTimeAtStart: Math.max(0, game.playTimeInMilliseconds - elapsed),
    counts: countsPlaytime,
  });
  if (added) {
    notify("game_added", `${title} added. Counting playtime.`, game);
    // its artwork comes with the library
    syncLibrary().then(refreshRecents);
  }
  if (needsPlayer(cloud)) {
    notify(
      cloud.state === "conflict" ? "save_conflict" : "save_behind",
      cloud.state === "conflict"
        ? `${title}: save conflict. This session won't upload.`
        : `${title}: the cloud has a newer save. This session won't upload.`,
      game
    );
  }
}

/**
 * A running shortcut joined the library (added, or found to be a game of
 * it): its session counts from when the game started.
 */
export function shortcutAdded(pending: PendingShortcut, started: SessionStart, linked: boolean) {
  const { game } = started;
  const store = useStore.getState();
  const elapsed = Math.max(0, Date.now() - pending.startedAt);
  store.setShortcut(pending.shortcutId, game.key);
  store.setPending(pending.shortcutId, null);
  store.putGame({ ...game, running: true });
  store.startSession(game.key, {
    startedAt: pending.startedAt,
    // the backend counted the time played until now
    playTimeAtStart: Math.max(0, game.playTimeInMilliseconds - (started.countsPlaytime ? elapsed : 0)),
    counts: started.countsPlaytime,
  });
  const title = game.title ?? pending.name;
  const choose = game.shop === "custom" && !!pending.info.hasCloud;
  notify(
    "session_counts",
    choose ? "This session counts. Choose its save location after you quit." : "This session counts.",
    game,
    linked ? title : `${title} added to Hydra`
  );
}

async function gameClosed(key: string) {
  unclaimed.delete(key);
  const store = useStore.getState();
  store.endSession(key);
  // With automatic sync on, the session's save uploads now.
  const before = findGame(store, key)?.cloud;
  const uploads = !!before?.available && !!before.automatic;
  if (uploads) store.setSyncing(key, "upload");
  const ended = await endSession(key);
  if (uploads) useStore.getState().setSyncing(key, null);
  if (!ended.ok) {
    if (ended.error === "launcher_running") {
      const game = findGame(useStore.getState(), key);
      notify("close_launcher", "Close Hydra on the desktop to save this session.", game);
    }
    return;
  }
  const { game, cloud } = ended.data;
  if (game) useStore.getState().putGame(game);
  const title = game?.title ?? "Your game";
  if (cloud.available && cloud.action === "upload") notify("save_uploaded", `${title}: save uploaded.`, game);
  else if (cloud.available && cloud.state === "conflict") {
    notify("save_conflict", `${title}: save conflict. Choose the save to keep.`, game);
  }
  // A custom game's saves are where the player says.
  if (game?.shop === "custom" && cloud.available) {
    await loadSaves(key);
    if (needsFolder(useStore.getState(), key)) notify("choose_folder", `${title}: choose its save location.`, game);
  }
  await refreshRecents();
  await sweepSaves();
}

/** `launched`: when the app started, if before now. */
async function appStarted(app: SteamApp, launched: number | null = null) {
  if (!isShortcut(app)) {
    await gameStarted(String(app.appid), app.display_name, false, launched);
    return;
  }
  const startedAt = launched ?? Date.now();
  const found = await lookUpShortcut(app);
  if (!found) return;
  const { executable, info } = found;
  if (info.game) await gameStarted(info.game.key, info.game.title ?? app.display_name, true, launched);
  else offer(app, executable, info, startedAt);
}

function appClosed(appId: string) {
  const store = useStore.getState();
  if (store.pending[appId]) {
    // not added: nothing was counted
    store.setPending(appId, null);
    return;
  }
  const key = keyOf(appId);
  if (key) void gameClosed(key);
}

/** The last game closed: so did the unidentified ones. */
function closeUnclaimed(closing?: SteamApp) {
  if (runningApps().some((app) => app.appid !== closing?.appid)) return;
  for (const key of [...unclaimed]) void gameClosed(key);
}

const active = new Set<string>();
/** Each app's start and close, one after the other. */
const queues = new Map<string, Promise<void>>();

/**
 * Runs an app's start or close after the one before: a shortcut's start
 * looks its game up first, and a close that comes meanwhile must find the
 * session (or the offer) it ends.
 */
function inOrder(appId: string, work: () => Promise<void> | void) {
  const next = (queues.get(appId) ?? Promise.resolve())
    .then(work)
    .catch((error: unknown) => console.error("Hydra: app", appId, error));
  queues.set(appId, next);
  void next.then(() => {
    if (queues.get(appId) === next) queues.delete(appId);
  });
}

/** No game runs, and none is being started, closed or synced. */
export function nothingRuns(): boolean {
  const { sessions, pending, syncing } = useStore.getState();
  const busy = [sessions, pending, syncing].some((record) => Object.keys(record).length > 0);
  return !busy && queues.size === 0 && unclaimed.size === 0 && runningApps().length === 0;
}

/**
 * Running games the panel doesn't follow yet: their start failed (Steam
 * slow to give a shortcut's executable, the backend busy or failing), or
 * Steam never told it. Tried again each time the panel opens.
 */
export function catchUp() {
  const store = useStore.getState();
  if (booting || !store.status || store.blocked) return;
  for (const app of runningApps()) {
    const appId = String(app.appid);
    if (queues.has(appId) || store.pending[appId]) continue;
    const key = keyOf(appId);
    if (key && store.sessions[key]) continue;
    active.add(appId);
    inOrder(appId, () => appStarted(app, launchedAt(app)));
  }
}

export function onAppLifetime(notification: AppLifetimeNotification) {
  const app = steamApp(notification.unAppID);
  if (!app) return;
  const appId = String(app.appid);
  if (notification.bRunning) {
    if (active.has(appId)) return;
    active.add(appId);
    inOrder(appId, () => appStarted(app));
    return;
  }
  const started = active.delete(appId);
  inOrder(appId, () => {
    const store = useStore.getState();
    const key = keyOf(appId);
    if (started || store.pending[appId] || (key && store.sessions[key])) appClosed(appId);
    closeUnclaimed(app);
  });
}
