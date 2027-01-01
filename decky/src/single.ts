// One copy of the plugin at a time. Decky can load the frontend again without
// unloading the copy before (an update whose files land while the plugin
// loads). Each copy is a module of its own, so what tells a copy about the
// other is kept on the window.

const NAME = "Hydra";
const LIVE = "__hydraDeckyPlugin";
/** When Decky's list is looked at again: a copy loading meanwhile lands later. */
const PRUNE_AFTER_MS = [0, 2_000, 15_000];

interface Copy {
  dismount(): void;
}

interface Entry {
  name: string;
  icon?: unknown;
  content?: unknown;
}

interface Loader {
  plugins?: Entry[];
  deckyState?: {
    setPlugins?: (plugins: Entry[]) => void;
    publicState?: () => { activePlugin?: Entry | null };
    closeActivePlugin?: () => void;
  };
}

type Shared = { [LIVE]?: Copy; DeckyPluginLoader?: Loader };

const shared = window as unknown as Shared;

/** Takes the copy before this one off Steam's pages. */
export function retirePrevious() {
  const previous = shared[LIVE];
  delete shared[LIVE];
  try {
    previous?.dismount();
  } catch (error) {
    console.error("Hydra: retiring the copy before", error);
  }
}

/**
 * Decky's own list keeps one Hydra, the copy with this icon. One that left
 * Decky's window has no content: Decky shows no button for it, and still lists
 * it in its settings.
 */
function tidy(icon: unknown, left: boolean) {
  const loader = shared.DeckyPluginLoader;
  const plugins = loader?.plugins;
  const own = Array.isArray(plugins) ? plugins.find((entry) => entry.icon === icon) : undefined;
  if (!loader || !plugins || !own) return;
  const leaves = left && !!own.content;
  const kept = plugins
    .filter((entry) => entry.name !== NAME || entry === own)
    .map((entry) => (entry === own && leaves ? { ...entry, content: undefined } : entry));
  if (kept.length === plugins.length && !leaves) return;
  loader.plugins = kept;
  loader.deckyState?.setPlugins?.(kept);
  if (leaves && loader.deckyState?.publicState?.().activePlugin?.name === NAME) {
    loader.deckyState.closeActivePlugin?.();
  }
}

/**
 * This copy is the plugin now. `icon` is the one it gave Decky, which tells
 * its entry in Decky's list from a retired copy's. `release` is for when Decky
 * unloads the copy, `leaveWindow` takes it out of Decky's window.
 */
export function claim(dismount: () => void, icon: unknown): { release: () => void; leaveWindow: () => void } {
  const copy: Copy = { dismount };
  shared[LIVE] = copy;
  let left = false;
  const look = () => {
    try {
      if (shared[LIVE] === copy) tidy(icon, left);
    } catch (error) {
      console.error("Hydra: Decky's plugin list", error);
    }
  };
  const timers = PRUNE_AFTER_MS.map((after) => window.setTimeout(look, after));
  return {
    release() {
      timers.forEach((timer) => window.clearTimeout(timer));
      if (shared[LIVE] === copy) delete shared[LIVE];
    },
    leaveWindow() {
      if (left) return;
      left = true;
      look();
    },
  };
}
