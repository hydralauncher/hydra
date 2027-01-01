// The Hydra button on Steam's game page: the Hydra mark with the save's
// cloud status and Hydra desktop's word for it, beside Steam's controller
// and gear buttons. Pressing it opens this plugin at that game. A non-Steam
// shortcut gets it once it is a game of the library, and also Hydra's play
// time as one more column beside Steam's.

import { routerHook } from "@decky/api";
import {
  afterPatch,
  findSP,
  Focusable,
  Navigation,
  playSectionClasses,
  QuickAccessTab,
} from "@decky/ui";
import {
  cloneElement,
  isValidElement,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactElement,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";
import { getCloudStatus, getGame, getShortcut } from "./backend";
import { LOCALE, buttonStatus } from "./format";
import { BADGES, MARK, type GlyphName } from "./glyphs";
import { useNow } from "./hooks";
import { loadSaves } from "./sessions";
import { openSideItem } from "./side-item";
import { APP_TYPE_GAME, APP_TYPE_SHORTCUT, shortcutExecutable } from "./steam";
import { findGame, needsFolder, playTimeNow, useStore, type RunningSession } from "./store";
import { click, sawPlayBarButton } from "./usage";

/** React's fiber tag of a class component. */
const CLASS_COMPONENT = 1;
/** React's fiber tag of a `forwardRef` component. */
const FORWARD_REF = 11;
/** How long a save's state from the cloud is shown without asking again. */
const FRESH_MS = 60_000;

const SPIN_CSS =
  "@keyframes hydra-cloud-spin{to{transform:rotate(360deg)}}" +
  ".hydra-cloud-spin{animation:hydra-cloud-spin .9s linear infinite}" +
  "@media (prefers-reduced-motion:reduce){.hydra-cloud-spin{animation:none}}";

let glyphCount = 0;

/** The Hydra mark with a status badge, 24 px, in the text colour. */
export function CloudGlyph({ name }: { name: GlyphName }) {
  // Each glyph cuts its badge out with a mask of its own.
  const mask = useMemo(() => `hydra-cloud-${++glyphCount}`, []);
  const { cut, badge } = BADGES[name];
  const html =
    (name === "spinner" ? `<style>${SPIN_CSS}</style>` : "") +
    `<defs><mask id="${mask}" maskUnits="userSpaceOnUse" x="0" y="0" width="24" height="24">` +
    `<rect width="24" height="24" fill="#fff"/>${cut}</mask></defs>` +
    // Steam's play bar CSS fills its buttons' svg white, even on the focused
    // white button. A fill on the group wins over that.
    `<g fill="currentColor"><g mask="url(#${mask})">${MARK}</g>${badge}</g>`;
  return (
    <svg
      viewBox="0 0 24 24"
      width="24"
      height="24"
      fill="currentColor"
      aria-hidden="true"
      style={{ flexShrink: 0 }}
      dangerouslySetInnerHTML={{ __html: html }}
    />
  );
}

const loading = new Set<string>();

/** Looks the game up in the library, then asks the cloud when its state is old. */
async function loadPage(key: string) {
  if (loading.has(key)) return;
  loading.add(key);
  try {
    let game = findGame(useStore.getState(), key);
    if (!game) {
      const answer = await getGame(key);
      if (!answer.ok) {
        // Any other failure (Hydra open on the desktop, …) hides the button
        // until the next visit.
        if (answer.error === "not_in_library") useStore.getState().setPageGame(key, null);
        return;
      }
      game = answer.data;
      useStore.getState().setPageGame(key, game);
    }
    const checkedAt = Date.parse(game.cloud?.checkedAt ?? "");
    if (Date.now() - checkedAt < FRESH_MS) return;
    if (useStore.getState().syncing[key]) return;
    useStore.getState().setChecking(key, true);
    const cloud = await getCloudStatus(key);
    useStore.getState().setChecking(key, false);
    if (!cloud.ok) return;
    useStore.getState().updateCloud(key, cloud.data);
    // a custom game may still need its save folder
    if (game.shop === "custom" && cloud.data.available) await loadSaves(key);
  } finally {
    loading.delete(key);
  }
}

/** The library's game for a shortcut, by its executable in Steam. */
async function loadShortcut(appId: string, name: string) {
  if (loading.has(`shortcut:${appId}`)) return;
  loading.add(`shortcut:${appId}`);
  try {
    const executable = await shortcutExecutable(Number(appId));
    if (!executable) return;
    const answer = await getShortcut(appId, executable, name);
    if (answer.ok) useStore.getState().setShortcut(appId, answer.data.game?.key ?? null);
  } finally {
    loading.delete(`shortcut:${appId}`);
  }
}

/** Opens Steam's Quick Access Menu on this plugin, at the game. */
function openPanel(key: string) {
  useStore.getState().setRoute({ name: "game", key });
  openSideItem(openInDecky);
}

/** Opens Decky's window on this plugin. */
function openInDecky() {
  // Decky has no public call to open one plugin, only its tab.
  const loader = (window as unknown as {
    DeckyPluginLoader?: { deckyState?: { setActivePlugin?: (name: string) => void } };
  }).DeckyPluginLoader;
  loader?.deckyState?.setActivePlugin?.("Hydra");
  Navigation.OpenQuickAccessMenu(QuickAccessTab.Decky);
}

function HydraButton({ appId, shortcut, name }: { appId: string; shortcut: boolean; name: string }) {
  const connected = useStore((state) => !!state.status && !state.blocked);
  const key = useStore((state) => (shortcut ? state.shortcuts[appId] : appId));
  const game = useStore((state) => (key ? findGame(state, key) : undefined));
  const checking = useStore((state) => !!key && !!state.checking[key]);
  const syncing = useStore((state) => (key ? state.syncing[key] : undefined));
  const folderNeeded = useStore((state) => !!key && needsFolder(state, key));

  useEffect(() => {
    if (!connected) return;
    if (key) void loadPage(key);
    else if (shortcut && key === undefined) void loadShortcut(appId, name);
  }, [appId, key, shortcut, name, connected]);

  const drawn = connected && !!key && !!game;
  useEffect(() => {
    if (drawn) sawPlayBarButton();
  }, [appId, drawn]);

  if (!connected || !key || !game) return null;
  const { glyph, label } =
    folderNeeded && !syncing
      ? { glyph: "warning" as GlyphName, label: "Choose save folder" }
      : buttonStatus(game.cloud, checking, syncing);
  const open = () => {
    click("hydra_button", "steam_game_page");
    openPanel(key);
  };

  // Steam's own play bar buttons are this Focusable with the same class;
  // focus turns them white with dark contents.
  return (
    <Focusable
      className={playSectionClasses.MenuButton}
      noFocusRing
      {...{ focusable: true }}
      role="button"
      aria-label={`Hydra cloud save: ${label}`}
      onActivate={open}
      onClick={open}
      style={{
        width: "auto",
        display: "flex",
        alignItems: "center",
        gap: 10,
        padding: "0 16px 0 12px",
        boxSizing: "border-box",
      }}
    >
      <CloudGlyph name={glyph} />
      <span style={{ fontSize: 16, lineHeight: "20px", fontWeight: 500, whiteSpace: "nowrap" }}>
        {label}
      </span>
    </Focusable>
  );
}

// ---- Hydra's play time beside Steam's, on a non-Steam game's page
//
// Steam counts a shortcut's play time on this device only; Hydra's is the
// account's. The column is a copy of Steam's own, with a small Hydra mark
// before its label.

/** Marks the column, so Steam's own is found without it. */
const OURS = "data-hydra-playtime";
const PLAY_TIME_TOKEN = "#AppDetails_SectionTitle_PlayTime";

interface Words {
  label: string;
  value: string;
}

/** Steam's rule for its play time column: `48 minutes`, then `2 hours`, `10.1 hours`. */
function steamPlaytime(minutes: number): string {
  if (minutes < 120) return `${minutes} minutes`;
  const hours = Math.round(minutes / 6) / 10;
  return `${hours.toLocaleString(LOCALE, { maximumFractionDigits: 1 })} hours`;
}

/**
 * What Steam's own play time column would say for these minutes, in Steam's
 * language. That column is a class component whose render reads only its
 * props, so it can be rendered here with Hydra's minutes and read.
 */
function steamWords(stats: Element, minutes: number): Words | null {
  const column = stats.querySelector(`.${playSectionClasses.Playtime}:not([${OURS}])`);
  let fiber = column ? fiberOf(column) : null;
  for (let depth = 0; fiber && fiber.tag !== CLASS_COMPONENT && depth < 4; depth++) {
    fiber = fiber.return;
  }
  const props = fiber?.memoizedProps as { details?: object } | undefined;
  if (!fiber || fiber.tag !== CLASS_COMPONENT || !props?.details) return null;
  try {
    const Column = fiber.type as new (props: object) => { render(): ReactNode };
    const tree = new Column({ ...props, details: { ...props.details, nPlaytimeForever: minutes } }).render();
    const right = isValidElement(tree) ? elementChildren(tree)[1] : null;
    if (!isValidElement(right)) return null;
    const [label, value] = elementChildren(right).map((line) =>
      isValidElement(line) ? elementChildren(line)[0] : null
    );
    return typeof label === "string" && typeof value === "string" ? { label, value } : null;
  } catch {
    return null;
  }
}

function fallbackWords(minutes: number): Words {
  const localization = (window as unknown as {
    LocalizationManager?: { LocalizeString?: (token: string) => string | undefined };
  }).LocalizationManager;
  const label = localization?.LocalizeString?.(PLAY_TIME_TOKEN);
  return { label: label && label !== PLAY_TIME_TOKEN ? label : "Play Time", value: steamPlaytime(minutes) };
}

function PlaytimeColumn({ stats, milliseconds }: { stats: Element; milliseconds: number }) {
  const minutes = Math.floor(milliseconds / 60_000);
  // Asked once a minute, not on every tick of a running game.
  const words = useMemo(() => steamWords(stats, minutes) ?? fallbackWords(minutes), [stats, minutes]);
  // Like Steam's, the column waits for the first minute.
  if (minutes < 1) return null;
  return (
    <div className={`${playSectionClasses.GameStat} ${playSectionClasses.Playtime}`} {...{ [OURS]: "" }}>
      <div className={playSectionClasses.GameStatRight}>
        <div
          className={playSectionClasses.PlayBarLabel}
          style={{ display: "flex", alignItems: "center", gap: 5 }}
        >
          {/* The mark sits on the label's capitals, in the label's colour. */}
          <svg
            viewBox="0 0 24 24"
            width="15"
            height="15"
            role="img"
            aria-label="Hydra"
            style={{ flexShrink: 0, marginTop: -2 }}
            dangerouslySetInnerHTML={{ __html: `<g fill="currentColor">${MARK}</g>` }}
          />
          <span>{words.label}</span>
        </div>
        <div className={playSectionClasses.PlayBarDetailLabel}>{words.value}</div>
      </div>
    </div>
  );
}

/** The column while the game runs: the session's time is added as it passes. */
function LivePlaytimeColumn({ stats, session }: { stats: Element; session: RunningSession }) {
  const now = useNow();
  return <PlaytimeColumn stats={stats} milliseconds={playTimeNow(session, now)} />;
}

/**
 * Puts the column at the end of Steam's stats row. Steam draws that row in
 * a MobX class component, whose render can't be patched for good, so the
 * column goes in through a portal from this hidden anchor in the button group.
 */
function HydraPlaytime({ appId }: { appId: string }) {
  const anchor = useRef<HTMLSpanElement>(null);
  const [stats, setStats] = useState<Element | null>(null);
  const connected = useStore((state) => !!state.status && !state.blocked);
  const key = useStore((state) => state.shortcuts[appId]);
  const game = useStore((state) => (key ? findGame(state, key) : undefined));
  const session = useStore((state) => (key ? state.sessions[key] : undefined));

  useEffect(() => {
    // The anchor's parent is the button group, and the group's is the play bar.
    const bar = anchor.current?.parentElement?.parentElement;
    if (!bar) return;
    const find = () => setStats(bar.querySelector(`.${playSectionClasses.GameStatsSection}`));
    find();
    // Steam draws the row again when the game starts or stops.
    const observer = new MutationObserver(find);
    observer.observe(bar, { childList: true, subtree: true });
    return () => observer.disconnect();
  }, []);

  let column: ReactNode = null;
  if (connected && game && stats) {
    column = session ? (
      <LivePlaytimeColumn stats={stats} session={session} />
    ) : (
      <PlaytimeColumn stats={stats} milliseconds={game.playTimeInMilliseconds} />
    );
  }
  return (
    <span ref={anchor} style={{ display: "none" }}>
      {column && stats && createPortal(column, stats)}
    </span>
  );
}

// ---- putting the button in Steam's play bar

type Render = (props: PlayBarProps, ref: unknown) => ReactNode;

interface PlayBarProps {
  overview?: { appid?: number; app_type?: number; display_name?: string };
  details?: unknown;
}

interface ForwardRef {
  render: Render;
}

interface Fiber {
  tag: number;
  type: unknown;
  memoizedProps?: Record<string, unknown>;
  stateNode?: { forceUpdate?: () => void } | null;
  return: Fiber | null;
}

/** The play bar component with its patch and the render under it, once patched. */
let patched: { type: ForwardRef; render: Render; patch: Render; retire: () => void } | null = null;

/** On a patched render: the render under it. Another copy of the plugin reads it. */
const UNDER = "__hydraRenderUnder";
/** The keys of what the patch adds to the button group. */
const BUTTON_KEY = "hydra";
const PLAYTIME_KEY = "hydra-playtime";

/** Steam's own render, under the patches that copies of the plugin left. */
function steamRender(render: Render): Render {
  const underOf = (patch: Render): Render | undefined => (patch as unknown as Record<string, Render>)[UNDER];
  let under = render;
  for (let next = underOf(under); next; next = underOf(under)) under = next;
  return under;
}

/** A copy from before 1.1.1 can't be taken off: what it added goes. */
function isOurs(node: ReactNode): boolean {
  return isValidElement(node) && (node.key === BUTTON_KEY || node.key === PLAYTIME_KEY);
}

function fiberOf(node: Element): Fiber | null {
  const key = Object.keys(node).find((k) => k.startsWith("__reactFiber"));
  return key ? (node as unknown as Record<string, Fiber>)[key] : null;
}

/**
 * Steam's play bar on the page shown now: the component that lays out Play,
 * the stats and the controller and gear buttons. It's found from the gear
 * button up, as it isn't exported.
 */
function playBarFiber(): Fiber | null {
  const gear = findSP()?.document?.querySelector(`.${playSectionClasses.MenuButtonContainer}`);
  let fiber = gear ? fiberOf(gear) : null;
  for (let depth = 0; fiber && depth < 30; depth++, fiber = fiber.return) {
    const props = fiber.memoizedProps;
    if (fiber.tag === FORWARD_REF && props?.overview && props?.details) return fiber;
  }
  return null;
}

/** Renders the page's play bar again, through its nearest class component. */
function rerender(fiber: Fiber | null) {
  for (let node = fiber; node; node = node.return) {
    if (typeof node.stateNode?.forceUpdate === "function") {
      node.stateNode.forceUpdate();
      return;
    }
  }
}

function elementChildren(element: ReactElement): ReactNode[] {
  return ([] as ReactNode[]).concat((element.props as { children?: ReactNode }).children ?? []);
}

/** The group of the controller and gear buttons: the gear gets the play bar's props. */
function isButtonGroup(node: ReactNode): node is ReactElement {
  return (
    isValidElement(node) &&
    elementChildren(node).some(
      (child) => isValidElement(child) && "setSections" in (child.props as object)
    )
  );
}

function withButton(tree: ReactNode, props: PlayBarProps): ReactNode {
  const appId = props.overview?.appid;
  const type = props.overview?.app_type;
  if (!appId || (type !== APP_TYPE_GAME && type !== APP_TYPE_SHORTCUT) || !isValidElement(tree)) {
    return tree;
  }
  const children = elementChildren(tree);
  const index = children.findIndex(isButtonGroup);
  if (index < 0) return tree;
  const group = children[index] as ReactElement;
  const shortcut = type === APP_TYPE_SHORTCUT;
  const next = [...children];
  next[index] = cloneElement(
    group,
    undefined,
    shortcut ? <HydraPlaytime key={PLAYTIME_KEY} appId={String(appId)} /> : null,
    <HydraButton
      key={BUTTON_KEY}
      appId={String(appId)}
      shortcut={shortcut}
      name={props.overview?.display_name ?? ""}
    />,
    ...elementChildren(group).filter((child) => !isOurs(child))
  );
  return cloneElement(tree, undefined, ...next);
}

function patchPlayBar(): boolean {
  if (patched) return true;
  const fiber = playBarFiber();
  if (!fiber) return false;
  const type = fiber.type as ForwardRef;
  const render = steamRender(type.render);
  // React reads `render` on every render, so the component keeps its identity
  // and nothing on the page remounts.
  let retired = false;
  const patch: Render = function (this: unknown, props, ref) {
    const tree = render.call(this, props, ref);
    if (retired) return tree;
    try {
      return withButton(tree, props);
    } catch (error) {
      console.error("Hydra: play bar button", error);
      return tree;
    }
  };
  // not enumerable: another plugin's patch copies a render's own properties
  Object.defineProperty(patch, UNDER, { value: render });
  type.render = patch;
  patched = { type, render, patch, retire: () => void (retired = true) };
  rerender(fiber);
  return true;
}

let retry: number | undefined;

/** The first look for the play bar, after the route renders. */
const FIRST_TRY_MS = 50;
/** The next looks, until the page drew its play bar (6 s at most). */
const RETRY_MS = 150;
const MAX_TRIES = 40;

/** The page draws its play bar a moment after the route renders. */
function patchSoon() {
  if (patched) return;
  window.clearTimeout(retry);
  let tries = 0;
  const attempt = () => {
    if (patchPlayBar() || ++tries >= MAX_TRIES) return;
    retry = window.setTimeout(attempt, RETRY_MS);
  };
  retry = window.setTimeout(attempt, FIRST_TRY_MS);
}

const APP_ROUTE = "/library/app/:appid";

/** Adds the button to every game page. Returns what takes it away. */
export function installPlayBarButton(): () => void {
  // The route's own patch runs when Decky builds the routes; the page's
  // render function runs on every visit.
  const routePatch = routerHook.addPatch(APP_ROUTE, (route) => {
    const page = (route as { children?: { props?: Record<string, unknown> } }).children?.props;
    if (page && typeof page.renderFunc === "function") {
      afterPatch(page, "renderFunc", (_args: unknown[], ret: unknown) => {
        patchSoon();
        return ret;
      });
    }
    return route;
  });
  patchSoon();
  return () => {
    window.clearTimeout(retry);
    routerHook.removePatch(APP_ROUTE, routePatch);
    if (patched) {
      // Another patch on top (a newer copy's, another plugin's) stays: under it, this one adds nothing more.
      patched.retire();
      if (patched.type.render === patched.patch) patched.type.render = patched.render;
      patched = null;
      rerender(playBarFiber());
    }
  };
}
