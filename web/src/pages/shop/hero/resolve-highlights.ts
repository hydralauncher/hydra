import type { ShopHighlight } from "@types";
import type { ShopItem } from "../catalogue/shop-model";

const HYDRA_WIDGETS = "hydra";

export interface ResolvedHighlight {
  highlight: ShopHighlight;
  items: readonly ShopItem[];
  sceneItems: readonly ShopItem[];
}

const belongsTo = (
  item: ShopItem,
  { type, key }: ShopHighlight["sources"][number]
) => {
  if (item.kind === "frame") {
    return type === "frames" && item.collection.slug === key;
  }
  if (type !== "widgets") return false;
  return item.kind === "hydra-widget"
    ? key === HYDRA_WIDGETS
    : item.game === key;
};

const alternate = (lists: readonly (readonly ShopItem[])[]) => {
  const longest = Math.max(0, ...lists.map(({ length }) => length));
  return Array.from({ length: longest }, (_, index) =>
    lists.flatMap((list) => list[index] ?? [])
  ).flat();
};

export function resolveHighlights(
  highlights: readonly ShopHighlight[],
  catalogue: readonly ShopItem[]
): ResolvedHighlight[] {
  return highlights.flatMap((highlight) => {
    const seen = new Set(highlight.hiddenItems);
    const lists = highlight.sources.map((source) =>
      catalogue.filter((item) => {
        if (seen.has(item.id) || !belongsTo(item, source)) return false;
        seen.add(item.id);
        return true;
      })
    );
    const items = lists.flat();
    return items.length > 0
      ? [{ highlight, items, sceneItems: alternate(lists) }]
      : [];
  });
}
