import { createContext, useContext, useRef, useState } from "react";
import type { CSSProperties, MouseEventHandler, ReactNode } from "react";
import * as DropdownMenuPrimitive from "@radix-ui/react-dropdown-menu";
import cn from "classnames";
import { CheckIcon } from "@primer/octicons-react";
import { Button } from "@renderer/components";
import {
  PHONE_LAYOUT_QUERY,
  useMediaQuery,
} from "@renderer/components/sidebar/sidebar-state";
import { useFormat } from "@renderer/hooks";
import { TabMenuSheetHeader } from "./tab-menu-sheet";
import "./tab-menu.scss";

const MENU_SIDE_OFFSET = 6;
const MENU_COLLISION_PADDING = 16;

const SheetTitleContext = createContext<string | null>(null);

interface TabMenuContentProps
  extends DropdownMenuPrimitive.DropdownMenuContentProps {
  label: string;
  onClose: () => void;
}

export function TabMenuContent({
  label,
  style,
  onClose,
  children,
  ...contentProps
}: Readonly<TabMenuContentProps>) {
  const isSheet = useMediaQuery(PHONE_LAYOUT_QUERY);

  return (
    <DropdownMenuPrimitive.Portal>
      <DropdownMenuPrimitive.Content
        loop
        collisionPadding={MENU_COLLISION_PADDING}
        aria-label={label}
        className="showcase-menu"
        style={isSheet ? undefined : style}
        {...contentProps}
      >
        <SheetTitleContext value={isSheet ? label : null}>
          {isSheet && <TabMenuSheetHeader title={label} onClose={onClose} />}
          {children}
        </SheetTitleContext>
      </DropdownMenuPrimitive.Content>
    </DropdownMenuPrimitive.Portal>
  );
}

interface TabMenuSquareProps {
  icon: ReactNode;
  value: string;
  isActive?: boolean;
  count?: number;
}

interface TabMenuProps extends Pick<
  DropdownMenuPrimitive.DropdownMenuContentProps,
  "onInteractOutside"
> {
  label: string;
  trigger: ReactNode;
  square?: TabMenuSquareProps;
  track?: string;
  width?: number;
  minWidth?: number;
  maxHeight?: string;
  isDisabled?: boolean;
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  children: ReactNode;
}

export function TabMenu({
  label,
  trigger,
  square,
  track,
  width,
  minWidth,
  maxHeight,
  isDisabled = false,
  open,
  onOpenChange,
  children,
  ...contentProps
}: Readonly<TabMenuProps>) {
  const style = {
    width,
    minWidth,
    ...(maxHeight && { "--showcase-menu-max-height": maxHeight }),
  } as CSSProperties;
  const { formatNumber } = useFormat();
  const isPhone = useMediaQuery(PHONE_LAYOUT_QUERY);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const [isOwnOpen, setIsOwnOpen] = useState(false);
  const phoneSquare = isPhone ? square : undefined;

  const changeOpen = (isOpen: boolean) => {
    setIsOwnOpen(isOpen);
    onOpenChange?.(isOpen);
  };

  return (
    <DropdownMenuPrimitive.Root
      modal={false}
      open={open ?? isOwnOpen}
      onOpenChange={changeOpen}
    >
      <DropdownMenuPrimitive.Trigger asChild disabled={isDisabled}>
        <Button
          ref={triggerRef}
          theme="outline"
          className={cn("showcase-menu__trigger", {
            "showcase-menu__trigger--square": phoneSquare,
            "showcase-menu__trigger--active": phoneSquare?.isActive,
          })}
          data-track={track}
          aria-label={
            phoneSquare && [label, phoneSquare.value].filter(Boolean).join(": ")
          }
        >
          {phoneSquare ? (
            <>
              {phoneSquare.icon}
              {Boolean(phoneSquare.count) && (
                <span>{formatNumber(phoneSquare.count ?? 0)}</span>
              )}
            </>
          ) : (
            trigger
          )}
        </Button>
      </DropdownMenuPrimitive.Trigger>
      <TabMenuContent
        label={label}
        align="end"
        sideOffset={MENU_SIDE_OFFSET}
        style={style}
        onClose={() => changeOpen(false)}
        onCloseAutoFocus={() => {
          if (isPhone) triggerRef.current?.focus({ preventScroll: true });
        }}
        {...contentProps}
      >
        {children}
      </TabMenuContent>
    </DropdownMenuPrimitive.Root>
  );
}

export function TabMenuHeading({
  children,
}: Readonly<{ children: ReactNode }>) {
  const sheetTitle = useContext(SheetTitleContext);
  if (children === sheetTitle) return null;

  return (
    <DropdownMenuPrimitive.Label className="showcase-menu__heading">
      {children}
    </DropdownMenuPrimitive.Label>
  );
}

export function TabMenuSeparator() {
  return (
    <DropdownMenuPrimitive.Separator className="showcase-menu__separator" />
  );
}

export const TabMenuRadioGroup = DropdownMenuPrimitive.RadioGroup;

const keepMenuOpen = (event: Event) => event.preventDefault();

interface TabMenuRowProps {
  icon?: ReactNode;
  label: string;
  title?: string;
}

interface TabMenuRadioItemProps extends TabMenuRowProps {
  value: string;
  count?: number;
  mark?: "fill" | "check";
  keepOpen?: boolean;
  trailing?: ReactNode;
  onContextMenu?: MouseEventHandler<HTMLElement>;
}

export function TabMenuRadioItem({
  value,
  icon,
  label,
  title,
  count,
  mark = "fill",
  keepOpen = false,
  trailing,
  onContextMenu,
}: Readonly<TabMenuRadioItemProps>) {
  const { formatNumber } = useFormat();

  return (
    <DropdownMenuPrimitive.RadioItem
      value={value}
      title={title}
      textValue={label}
      onSelect={keepOpen ? keepMenuOpen : undefined}
      onContextMenu={onContextMenu}
      className={cn("showcase-menu__row", {
        "showcase-menu__row--fill": mark === "fill",
      })}
    >
      {icon}
      <span className="showcase-menu__label">{label}</span>
      {trailing}
      {count !== undefined && (
        <span className="showcase-menu__count">{formatNumber(count)}</span>
      )}
      {mark === "check" && (
        <DropdownMenuPrimitive.ItemIndicator asChild>
          <CheckIcon size={16} />
        </DropdownMenuPrimitive.ItemIndicator>
      )}
    </DropdownMenuPrimitive.RadioItem>
  );
}

interface TabMenuItemProps extends TabMenuRowProps {
  tone?: "default" | "soft" | "danger";
  track?: string;
  isDisabled?: boolean;
  keepOpen?: boolean;
  onSelect?: () => void;
}

export function TabMenuItem({
  icon,
  label,
  title,
  tone = "default",
  track,
  isDisabled = false,
  keepOpen = false,
  onSelect,
}: Readonly<TabMenuItemProps>) {
  return (
    <DropdownMenuPrimitive.Item
      title={title}
      data-track={track}
      disabled={isDisabled}
      onSelect={(event) => {
        if (keepOpen) keepMenuOpen(event);
        onSelect?.();
      }}
      className={cn("showcase-menu__row", `showcase-menu__row--${tone}`)}
    >
      {icon}
      <span className="showcase-menu__label">{label}</span>
    </DropdownMenuPrimitive.Item>
  );
}

interface TabMenuSwitchProps extends TabMenuRowProps {
  checked: boolean;
  onCheckedChange: (checked: boolean) => void;
}

export function TabMenuSwitch({
  icon,
  label,
  title,
  checked,
  onCheckedChange,
}: Readonly<TabMenuSwitchProps>) {
  return (
    <DropdownMenuPrimitive.CheckboxItem
      title={title}
      checked={checked}
      onCheckedChange={onCheckedChange}
      onSelect={keepMenuOpen}
      className="showcase-menu__row showcase-menu__row--switch"
    >
      {icon}
      <span className="showcase-menu__label">{label}</span>
      <span className="showcase-menu__switch" />
    </DropdownMenuPrimitive.CheckboxItem>
  );
}
