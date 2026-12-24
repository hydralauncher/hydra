import { useRef } from "react";
import type { KeyboardEvent, ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { GrabberIcon } from "@primer/octicons-react";
import cn from "classnames";
import { useFlip } from "./use-flip";
import { useRowDrag } from "./use-row-drag";
import "./sortable-list.scss";

interface SortableListProps<Item> {
  items: readonly Item[];
  getKey: (item: Item) => string;
  onReorder: (next: Item[]) => void;
  isHidden?: (item: Item) => boolean;
  isOff?: (index: number) => boolean;
  isLocked?: boolean;
  rowClassName?: (item: Item) => string | undefined;
  numberOf?: (item: Item, position: number) => number;
  children: (item: Item, index: number) => ReactNode;
}

const KEY_STEPS: Record<string, number> = { ArrowUp: -1, ArrowDown: 1 };

export function SortableList<Item>({
  items,
  getKey,
  onReorder,
  isHidden = () => false,
  isOff,
  isLocked = false,
  rowClassName,
  numberOf = (_item, position) => position + 1,
  children,
}: Readonly<SortableListProps<Item>>) {
  const { t } = useTranslation("user_profile");
  const movable = items.filter((item) => !isHidden(item));
  const listRef = useRef<HTMLDivElement>(null);
  const skipFlip = useFlip(listRef);

  const move = (from: number, to: number) => {
    if (isLocked) return;
    if (from < 0 || to < 0 || to >= movable.length || from === to) return;
    const next = [...movable];
    const [moved] = next.splice(from, 1);
    next.splice(to, 0, moved);
    onReorder(next);
  };

  const keys = movable.map(getKey);
  const startDrag = useRowDrag((fromKey, toKey) => {
    skipFlip.current = true;
    move(keys.indexOf(fromKey), keys.indexOf(toKey));
  });

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>, index: number) => {
    const step = KEY_STEPS[event.key];
    if (!step || event.target !== event.currentTarget) return;
    event.preventDefault();
    event.stopPropagation();
    move(index, index + step);
  };

  return (
    <div ref={listRef} className="sortable-list">
      {items.map((item, index) => {
        const key = getKey(item);
        const hidden = isHidden(item);
        const canDrag = !hidden && !isLocked;
        const position = movable.indexOf(item);
        return (
          <div
            key={key}
            data-key={key}
            data-drag={canDrag ? key : undefined}
            tabIndex={canDrag ? 0 : undefined}
            title={canDrag ? t("widget_ach_drag") : undefined}
            aria-keyshortcuts={canDrag ? "ArrowUp ArrowDown" : undefined}
            className={cn("sortable-list__row", rowClassName?.(item), {
              "sortable-list__row--hidden": hidden,
              "sortable-list__row--locked": !hidden && isLocked,
              "sortable-list__row--off": isOff?.(index),
            })}
            onPointerDown={canDrag ? startDrag : undefined}
            onKeyDown={
              canDrag ? (event) => onKeyDown(event, position) : undefined
            }
          >
            <GrabberIcon size={16} className="sortable-list__grip" />
            <span className="sortable-list__number">
              {hidden ? "" : numberOf(item, position)}
            </span>
            {children(item, index)}
          </div>
        );
      })}
    </div>
  );
}
