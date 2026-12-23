import { useRef } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import * as DropdownMenuPrimitive from "@radix-ui/react-dropdown-menu";
import {
  LinkIcon,
  PencilIcon,
  PlusIcon,
  TrashIcon,
} from "@primer/octicons-react";
import type { GameCollection } from "@types";
import {
  MENU_COLLISION_PADDING,
  TabMenuHeading,
  TabMenuItem,
  TabMenuSeparator,
} from "./tab-menu";
import "./library-collections.scss";

const MENU_WIDTH = 220;
const MENU_SIDE_OFFSET = 4;
const REPEAT_MS = 500;
const REPEAT_REACH = 8;
const REPEAT_TOUCH_REACH = 24;
const PRESS_EVENTS = [
  "pointerdown",
  "mousedown",
  "pointerup",
  "mouseup",
  "click",
] as const;

const ignoreRepeatedPress = (chosen: MouseEvent) => {
  const guard = new AbortController();
  let pressedAt = chosen.timeStamp;
  let isRepeat = false;

  const handlePress = (event: MouseEvent) => {
    if (event.type === "click" && event.detail === 0) return;
    if (event.type === "pointerdown") {
      const isTouch = (event as PointerEvent).pointerType === "touch";
      const distance = Math.hypot(
        event.clientX - chosen.clientX,
        event.clientY - chosen.clientY
      );
      if (distance > (isTouch ? REPEAT_TOUCH_REACH : REPEAT_REACH)) {
        guard.abort();
        return;
      }
      isRepeat = event.timeStamp - pressedAt < REPEAT_MS;
    } else if (event.detail > 1) {
      isRepeat = true;
    } else if (event.type === "mousedown" && !isRepeat) {
      guard.abort();
      return;
    }
    if (!isRepeat) return;
    if (event.type !== "pointerdown") event.preventDefault();
    event.stopImmediatePropagation();
    if (event.type === "click") pressedAt = event.timeStamp;
  };

  for (const type of PRESS_EVENTS) {
    window.addEventListener(type, handlePress, {
      capture: true,
      signal: guard.signal,
    });
  }
};

export type LibraryCollectionAction =
  "rename" | "show-on-overview" | "copy" | "delete";

export interface OpenCollectionMenu {
  collection: GameCollection;
  x: number;
  y: number;
}

interface LibraryCollectionMenuProps {
  menu: OpenCollectionMenu | null;
  onClose: () => void;
  onClosed: (action: LibraryCollectionAction | null) => void;
}

export function LibraryCollectionMenu({
  menu,
  onClose,
  onClosed,
}: Readonly<LibraryCollectionMenuProps>) {
  const { t } = useTranslation(["user_profile", "library"]);
  const actionRef = useRef<LibraryCollectionAction | null>(null);
  const clickRef = useRef<MouseEvent | null>(null);
  const choose = (action: LibraryCollectionAction) => () => {
    actionRef.current = action;
    if (clickRef.current) ignoreRepeatedPress(clickRef.current);
  };

  return (
    <DropdownMenuPrimitive.Root
      open={menu !== null}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
    >
      {createPortal(
        <DropdownMenuPrimitive.Trigger asChild>
          <span
            aria-hidden
            className="library-collection-anchor"
            style={{ left: menu?.x ?? 0, top: menu?.y ?? 0 }}
          />
        </DropdownMenuPrimitive.Trigger>,
        document.body
      )}
      <DropdownMenuPrimitive.Portal>
        <DropdownMenuPrimitive.Content
          align="start"
          loop
          sideOffset={MENU_SIDE_OFFSET}
          collisionPadding={MENU_COLLISION_PADDING}
          aria-label={menu?.collection.name}
          className="showcase-menu"
          style={{ width: MENU_WIDTH }}
          onClickCapture={({ nativeEvent }) => {
            clickRef.current = nativeEvent.detail > 0 ? nativeEvent : null;
          }}
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            const action = actionRef.current;
            actionRef.current = null;
            onClosed(action);
          }}
        >
          <TabMenuHeading>{menu?.collection.name}</TabMenuHeading>
          <TabMenuItem
            icon={<PencilIcon size={16} />}
            label={t("rename_collection", { ns: "library" })}
            track="collection_edit"
            onSelect={choose("rename")}
          />
          <TabMenuItem
            icon={<PlusIcon size={16} />}
            label={t("collection_show_on_overview")}
            track="profile_collection_show_on_overview"
            onSelect={choose("show-on-overview")}
          />
          <TabMenuItem
            icon={<LinkIcon size={16} />}
            label={t("collection_copy_link")}
            track="profile_collection_copy_link"
            onSelect={choose("copy")}
          />
          <TabMenuSeparator />
          <TabMenuItem
            icon={<TrashIcon size={16} />}
            label={t("delete_collection", { ns: "library" })}
            tone="danger"
            track="collection_edit"
            onSelect={choose("delete")}
          />
        </DropdownMenuPrimitive.Content>
      </DropdownMenuPrimitive.Portal>
    </DropdownMenuPrimitive.Root>
  );
}
