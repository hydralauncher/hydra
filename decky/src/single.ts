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
  content?: unknown;
}

interface Loader {
  plugins?: Entry[];
  deckyState?: { setPlugins?: (plugins: Entry[]) => void };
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

/** Decky's own list keeps one Hydra, the copy with this content. */
function prune(content: unknown) {
  const loader = shared.DeckyPluginLoader;
  const plugins = loader?.plugins;
  if (!Array.isArray(plugins) || !plugins.some((entry) => entry.content === content)) return;
  const kept = plugins.filter((entry) => entry.name !== NAME || entry.content === content);
  if (kept.length === plugins.length) return;
  loader!.plugins = kept;
  loader!.deckyState?.setPlugins?.(kept);
}

/**
 * This copy is the plugin now. `content` is the panel it gave Decky, which
 * tells its entry in Decky's list from a retired copy's. Returns what the
 * copy calls once Decky unloads it.
 */
export function claim(dismount: () => void, content: unknown): () => void {
  const copy: Copy = { dismount };
  shared[LIVE] = copy;
  const timers = PRUNE_AFTER_MS.map((after) =>
    window.setTimeout(() => {
      try {
        if (shared[LIVE] === copy) prune(content);
      } catch (error) {
        console.error("Hydra: Decky's plugin list", error);
      }
    }, after)
  );
  return () => {
    timers.forEach((timer) => window.clearTimeout(timer));
    if (shared[LIVE] === copy) delete shared[LIVE];
  };
}
