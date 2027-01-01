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
 * Decky's own list keeps one Hydra, the copy with this icon. Without content
 * Decky's window has no button for it, and its settings still list it.
 */
function tidy(icon: unknown, content: unknown) {
  const loader = shared.DeckyPluginLoader;
  const plugins = loader?.plugins;
  const own = Array.isArray(plugins) ? plugins.find((entry) => entry.icon === icon) : undefined;
  if (!loader || !plugins || !own) return;
  const changes = own.content !== content;
  const kept = plugins
    .filter((entry) => entry.name !== NAME || entry === own)
    .map((entry) => (entry === own && changes ? { ...entry, content } : entry));
  if (kept.length === plugins.length && !changes) return;
  loader.plugins = kept;
  loader.deckyState?.setPlugins?.(kept);
  if (changes && !content && loader.deckyState?.publicState?.().activePlugin?.name === NAME) {
    loader.deckyState.closeActivePlugin?.();
  }
}

/**
 * This copy is the plugin now. `icon` and `content` are the ones it gave Decky:
 * the icon tells its entry in Decky's list from a retired copy's. `release` is
 * for when Decky unloads the copy, `showInWindow` puts it in Decky's window or
 * takes it out.
 */
export function claim(
  dismount: () => void,
  icon: unknown,
  content: unknown
): { release: () => void; showInWindow: (show: boolean) => void } {
  const copy: Copy = { dismount };
  shared[LIVE] = copy;
  let inWindow = true;
  const look = () => {
    try {
      if (shared[LIVE] === copy) tidy(icon, inWindow ? content : undefined);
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
    showInWindow(show) {
      if (inWindow === show) return;
      inWindow = show;
      look();
    },
  };
}
