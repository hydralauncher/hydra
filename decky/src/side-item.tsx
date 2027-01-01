// Hydra's own item in Steam's side menu (the Quick Access Menu), above
// Decky's plug. Steam has no call for it, and Decky's own hook takes no other
// items: Decky counts the ones it added, and one more makes it add them all
// again on every render. So the menu is patched here too, as Decky does it.

import {
  afterPatch,
  createReactTreePatcher,
  findInReactTree,
  getReactRoot,
  Navigation,
  type Patch,
  type QuickAccessTab,
} from "@decky/ui";
import { useEffect, useLayoutEffect, useReducer, useRef, type ReactNode } from "react";
import { create } from "zustand";

/** The item's key in Steam's list. Steam's own are 0 to 8, Decky's is 999. */
const SIDE_ITEM = 49372;
/** How long the menu has to show the item once it is opened on it. */
const SHOW_TIMEOUT_MS = 500;

interface Item {
  key: number;
  title: ReactNode;
  /** What a screen reader says for the icon. */
  strTitle?: string;
  tab: ReactNode;
  panel: ReactNode;
  decky?: boolean;
}

/** One of Steam's two menus: a `memo` whose `type` Decky patched. */
interface Menu {
  type: (...args: unknown[]) => unknown;
}

interface Fiber {
  elementType: unknown;
  type: unknown;
  child: Fiber | null;
  sibling: Fiber | null;
  alternate: Fiber | null;
  stateNode?: { current?: Fiber } | null;
}

interface SideMenu {
  /** Steam's menu is patched: the item comes with its next render. */
  installed: boolean;
  /** The menu is open with Hydra's item in it, on any item. */
  open: boolean;
  /** The menu is open on Hydra's item. */
  visible: boolean;
}

const CLOSED: SideMenu = { installed: false, open: false, visible: false };

export const useSideMenu = create<SideMenu>(() => ({ ...CLOSED }));

/** Steam's menus, from the patches Decky keeps of them: it knows how to find them in each Steam version. */
function steamMenus(): Menu[] {
  const hook = (window as unknown as {
    __TABS_HOOK_INSTANCE?: Record<"qamBrowserViewPatch" | "qamEmbeddedPatch" | "qamPatch", { object?: Menu } | undefined>;
  }).__TABS_HOOK_INSTANCE;
  return [hook?.qamBrowserViewPatch, hook?.qamEmbeddedPatch, hook?.qamPatch]
    .map((patch) => patch?.object)
    .filter((menu): menu is Menu => typeof menu?.type === "function");
}

/** A menu that is on the page already keeps the render it was mounted with: it gets the patched one. */
function updateMounted(menus: Menu[]) {
  const host = document.getElementById("root");
  const root: Fiber | undefined = host ? getReactRoot(host) : undefined;
  const rest: (Fiber | null | undefined)[] = [root?.stateNode?.current ?? root];
  while (rest.length > 0) {
    const fiber = rest.pop();
    if (!fiber) continue;
    const menu = menus.find((known) => known === fiber.elementType);
    if (menu) {
      fiber.type = menu.type;
      if (fiber.alternate) fiber.alternate.type = menu.type;
    }
    rest.push(fiber.sibling, fiber.child);
  }
}

/** Opens the menu on Hydra's item, or does `instead` when it doesn't show: in VR this menu never opens. */
export function openSideItem(instead: () => void) {
  if (!useSideMenu.getState().installed) return instead();
  let shown = useSideMenu.getState().visible;
  const stop = useSideMenu.subscribe((state) => {
    shown ||= state.visible;
  });
  Navigation.OpenQuickAccessMenu(SIDE_ITEM as QuickAccessTab);
  window.setTimeout(() => {
    stop();
    if (!shown) instead();
  }, SHOW_TIMEOUT_MS);
}

/**
 * Puts Hydra in the side menu, from the next time the menu renders. `onOpen`
 * hears whether the menu is open with the item in it. Returns what takes the
 * item out again.
 */
export function installSideItem(icon: ReactNode, panel: ReactNode, onOpen: (open: boolean) => void): () => void {
  const item: Item = { key: SIDE_ITEM, title: null, strTitle: "Hydra", tab: icon, panel };
  let retired = false;

  // Steam keeps the list between renders, so what another copy of the plugin
  // added is still in it. Returns whether Hydra's item is new in the list.
  const place = (items: Item[]): boolean => {
    for (let index = items.length - 1; index >= 0; index--) {
      if (items[index].key === SIDE_ITEM && (retired || items[index] !== item)) items.splice(index, 1);
    }
    if (retired || items.includes(item)) return false;
    const decky = items.findIndex((other) => other.decky);
    items.splice(decky < 0 ? items.length : decky, 0, item);
    return true;
  };

  // Runs at the end of the menu's own render, so it can use hooks.
  const usePlacedItem = (args: unknown[], tree: unknown) => {
    const [, renderAgain] = useReducer((count: number) => count + 1, 0);
    const askedAgain = useRef(false);
    let added = false;
    let shown: Pick<SideMenu, "open" | "visible"> | null = null;
    try {
      const menu = args[0] as { visible?: boolean; vr?: boolean } | undefined;
      const list = findInReactTree(tree, (node) => Array.isArray(node?.props?.tabs))?.props as
        | { tabs: Item[]; activeTab?: number }
        | undefined;
      // VR has a menu of its own, without the items that aren't Steam's.
      if (list && !menu?.vr) {
        added = place(list.tabs);
        const open = !!menu?.visible;
        shown = { open, visible: open && (list.activeTab ?? SIDE_ITEM) === SIDE_ITEM };
      }
    } catch (error) {
      console.error("Hydra: the side menu", error);
    }
    useLayoutEffect(() => {
      if (retired || !shown) return;
      // Steam chose the open item before Hydra's was in the list. Once only:
      // a list that is new on every render would go on for ever.
      askedAgain.current = added && !askedAgain.current;
      if (askedAgain.current) return renderAgain();
      useSideMenu.setState(shown);
    });
    // Later than the effects of Decky's window, which listens for changes only from then on.
    useEffect(() => {
      if (!retired && shown) onOpen(shown.open);
    });
    useEffect(
      () => () => {
        if (retired) return;
        useSideMenu.setState({ open: false, visible: false });
        onOpen(false);
      },
      []
    );
    return tree;
  };
  const patchMenu = createReactTreePatcher(
    [(tree) => findInReactTree(tree, (node) => node?.props?.onFocusNavDeactivated)],
    usePlacedItem,
    "Hydra"
  );

  let patches: Patch[] = [];
  try {
    const menus = steamMenus();
    patches = menus.map((menu) => afterPatch(menu, "type", patchMenu));
    updateMounted(menus);
    useSideMenu.setState({ installed: patches.length > 0 });
  } catch (error) {
    console.error("Hydra: the side menu", error);
  }

  return () => {
    retired = true;
    useSideMenu.setState({ ...CLOSED });
    for (const patch of patches) {
      try {
        patch.unpatch();
      } catch (error) {
        console.error("Hydra: the side menu", error);
      }
    }
  };
}
