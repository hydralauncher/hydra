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
  const choose = (action: LibraryCollectionAction) => () => {
    actionRef.current = action;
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
