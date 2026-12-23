import type { CSSProperties, MouseEventHandler, ReactNode } from "react";
import * as DropdownMenuPrimitive from "@radix-ui/react-dropdown-menu";
import cn from "classnames";
import { CheckIcon } from "@primer/octicons-react";
import { Button } from "@renderer/components";
import { useFormat } from "@renderer/hooks";
import "./tab-menu.scss";

const MENU_SIDE_OFFSET = 6;
export const MENU_COLLISION_PADDING = 16;

interface TabMenuProps extends Pick<
  DropdownMenuPrimitive.DropdownMenuContentProps,
  "onInteractOutside" | "onCloseAutoFocus"
> {
  label: string;
  trigger: ReactNode;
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

  return (
    <DropdownMenuPrimitive.Root
      modal={false}
      open={open}
      onOpenChange={onOpenChange}
    >
      <DropdownMenuPrimitive.Trigger asChild disabled={isDisabled}>
        <Button
          theme="outline"
          className="showcase-menu__trigger"
          data-track={track}
        >
          {trigger}
        </Button>
      </DropdownMenuPrimitive.Trigger>
      <DropdownMenuPrimitive.Portal>
        <DropdownMenuPrimitive.Content
          align="end"
          loop
          sideOffset={MENU_SIDE_OFFSET}
          collisionPadding={MENU_COLLISION_PADDING}
          aria-label={label}
          className="showcase-menu"
          style={style}
          {...contentProps}
        >
          {children}
        </DropdownMenuPrimitive.Content>
      </DropdownMenuPrimitive.Portal>
    </DropdownMenuPrimitive.Root>
  );
}

export function TabMenuHeading({
  children,
}: Readonly<{ children: ReactNode }>) {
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
  countStyle?: "badge" | "plain";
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
  countStyle = "badge",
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
        <span
          className={
            countStyle === "plain"
              ? "showcase-menu__count--plain"
              : "showcase-menu__count"
          }
        >
          {formatNumber(count)}
        </span>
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
