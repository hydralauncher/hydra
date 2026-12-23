import React, { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import cn from "classnames";
import "./context-menu.scss";

export interface ContextMenuItemData {
  id: string;
  label: string;
  icon?: React.ReactNode;
  trailingIcon?: React.ReactNode;
  onClick?: () => void;
  onContextMenu?: (event: React.MouseEvent<HTMLElement>) => void;
  closeOnClick?: boolean;
  disabled?: boolean;
  danger?: boolean;
  separator?: boolean;
  submenu?: ContextMenuItemData[];
}

export interface ContextMenuProps {
  items: ContextMenuItemData[];
  visible: boolean;
  position: { x: number; y: number };
  onClose: () => void;
  children?: React.ReactNode;
  className?: string;
  forceOpenSubmenuId?: string;
}

// The desktop app's menu motion and placement (crates/hydra-gpui/src/components/menu_surface.rs and
// components/context_menu.rs).
const CLOSE_MS = 90;
// How far a menu stays inside the window.
const MARGIN = 10;
// A submenu sits flush with the menu's edge, its first row level with the
// parent row: the box's 4px inset plus its 1px border.
const SUBMENU_INSET = 5;
const SUBMENU_CLOSE_DELAY_MS = 120;

interface Placement {
  x: number;
  y: number;
  // Where the menu grows from, as fractions of its own box.
  originX: number;
  originY: number;
}

const samePlacement = (a: Placement, b: Placement) =>
  a.x === b.x &&
  a.y === b.y &&
  a.originX === b.originX &&
  a.originY === b.originY;

const clamp01 = (value: number) => Math.min(Math.max(value, 0), 1);

// A row's box inside its menu, from layout offsets so the menu's open
// transform doesn't skew it.
function offsetWithin(element: HTMLElement, root: HTMLElement) {
  let top = 0;
  let left = 0;
  let node: HTMLElement | null = element;

  while (node && node !== root) {
    top += node.offsetTop;
    left += node.offsetLeft;
    node = node.offsetParent as HTMLElement | null;
  }

  return {
    top: top + root.clientTop - root.scrollTop,
    left: left + root.clientLeft - root.scrollLeft,
  };
}

export function ContextMenu({
  items,
  visible,
  position,
  onClose,
  children,
  className,
  forceOpenSubmenuId,
}: ContextMenuProps) {
  const menuRef = useRef<HTMLDivElement>(null);
  const submenuRef = useRef<HTMLDivElement>(null);
  const rowRefs = useRef<Record<string, HTMLButtonElement | null>>({});
  const submenuCloseTimeout = useRef<number | null>(null);
  const isTouchOrPen = useRef(false);

  const [placement, setPlacement] = useState<Placement>({
    x: position.x,
    y: position.y,
    originX: 0,
    originY: 0,
  });
  const [submenuPlacement, setSubmenuPlacement] = useState<Placement>({
    x: 0,
    y: 0,
    originX: 0,
    originY: 0,
  });
  const [activeSubmenu, setActiveSubmenu] = useState<string | null>(null);
  const [hasModalOpen, setHasModalOpen] = useState(false);

  // Each open (or a re-open at a new point) grows in again; a close fades
  // the menu out before it unmounts.
  const [shown, setShown] = useState({
    visible,
    x: position.x,
    y: position.y,
  });
  const [openKey, setOpenKey] = useState(0);
  const [closing, setClosing] = useState(false);

  const reopened =
    visible && (position.x !== shown.x || position.y !== shown.y);

  if (visible !== shown.visible || reopened) {
    setShown({ visible, x: position.x, y: position.y });

    if (visible) {
      setOpenKey((key) => key + 1);
      setClosing(false);
      setActiveSubmenu(null);
    } else {
      setClosing(true);
    }
  }

  const openSubmenuId = forceOpenSubmenuId ?? activeSubmenu;

  // While it fades out, the menu keeps what it last showed.
  const frozen = useRef({ items, className, openSubmenuId });
  if (visible) {
    frozen.current = { items, className, openSubmenuId };
  }
  const view = frozen.current;

  useEffect(() => {
    if (!closing) return;

    const timeout = window.setTimeout(() => setClosing(false), CLOSE_MS);
    return () => window.clearTimeout(timeout);
  }, [closing]);

  useEffect(() => {
    return () => {
      if (submenuCloseTimeout.current) {
        window.clearTimeout(submenuCloseTimeout.current);
      }
    };
  }, []);

  useEffect(() => {
    if (!visible) return;

    const updateModalState = () => {
      const modalOpen = document.querySelector("[data-hydra-dialog]") !== null;
      setHasModalOpen((prev) => (prev === modalOpen ? prev : modalOpen));
    };

    const observer = new MutationObserver(updateModalState);
    observer.observe(document.body, { childList: true, subtree: true });

    updateModalState();

    return () => observer.disconnect();
  }, [visible]);

  useEffect(() => {
    if (!visible) return;

    const isInsideMenu = (target: Node) =>
      menuRef.current?.contains(target) === true ||
      submenuRef.current?.contains(target) === true;

    const handleClickOutside = (event: MouseEvent) => {
      const target = event.target as Element;

      if (isInsideMenu(target)) return;

      const isInsideOtherContextMenu =
        target.closest?.(".context-menu") != null;
      const isInsideModal =
        target.closest?.("[role='dialog']") != null ||
        target.closest?.("[data-hydra-dialog]") != null;

      if (isInsideOtherContextMenu || isInsideModal) return;

      onClose();
    };

    const handleEscape = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        onClose();
      }
    };

    const handleScroll = (event: Event) => {
      if (isInsideMenu(event.target as Node)) return;

      onClose();
    };

    document.addEventListener("mousedown", handleClickOutside);
    document.addEventListener("keydown", handleEscape);
    window.addEventListener("scroll", handleScroll, {
      capture: true,
      passive: true,
    });

    return () => {
      document.removeEventListener("mousedown", handleClickOutside);
      document.removeEventListener("keydown", handleEscape);
      window.removeEventListener("scroll", handleScroll, { capture: true });
    };
  }, [visible, onClose]);

  // At the pointer, flipped left or up when it would leave the window,
  // growing from the pointer.
  useLayoutEffect(() => {
    const menu = menuRef.current;
    if (!visible || !menu) return;

    const width = menu.offsetWidth;
    const height = menu.offsetHeight;

    const x =
      position.x + width > window.innerWidth - MARGIN
        ? Math.max(position.x - width, MARGIN)
        : position.x;
    const y =
      position.y + height > window.innerHeight - MARGIN
        ? Math.max(position.y - height, MARGIN)
        : position.y;

    const next: Placement = {
      x,
      y,
      originX: clamp01((position.x - x) / Math.max(width, 1)),
      originY: clamp01((position.y - y) / Math.max(height, 1)),
    };

    setPlacement((prev) => (samePlacement(prev, next) ? prev : next));
  }, [visible, openKey, position.x, position.y, items.length]);

  // Beside its row, flipped left or moved up to stay in the window, growing
  // from its row.
  useLayoutEffect(() => {
    const menu = menuRef.current;
    const submenu = submenuRef.current;
    const row = openSubmenuId ? rowRefs.current[openSubmenuId] : null;
    if (!visible || !menu || !submenu || !row) return;

    const offset = offsetWithin(row, menu);
    const rowLeft = placement.x + offset.left;
    const rowTop = placement.y + offset.top;
    const rowRight = rowLeft + row.offsetWidth;

    const width = submenu.offsetWidth;
    const height = submenu.offsetHeight;

    const right = rowRight + SUBMENU_INSET;
    const left = rowLeft - SUBMENU_INSET - width;
    const maxX = window.innerWidth - MARGIN - width;
    const flip =
      right > maxX && (left >= MARGIN || MARGIN - left <= right - maxX);
    const x = Math.max(flip ? left : Math.min(right, maxX), MARGIN);

    const top = rowTop - SUBMENU_INSET;
    const overflow = top + height - (window.innerHeight - MARGIN);
    const y = overflow > 0 ? Math.max(top - overflow, MARGIN) : top;

    const next: Placement = {
      x,
      y,
      originX: flip ? 1 : 0,
      originY: clamp01(
        (rowTop + row.offsetHeight / 2 - y) / Math.max(height, 1)
      ),
    };

    setSubmenuPlacement((prev) => (samePlacement(prev, next) ? prev : next));
  }, [visible, openKey, openSubmenuId, placement, items]);

  const trackPointer = (event: React.PointerEvent) => {
    isTouchOrPen.current = event.pointerType !== "mouse";
    if (isTouchOrPen.current && submenuCloseTimeout.current) {
      window.clearTimeout(submenuCloseTimeout.current);
      submenuCloseTimeout.current = null;
    }
  };

  const handleItemClick = (item: ContextMenuItemData) => {
    if (item.disabled) return;

    if (item.submenu) {
      setActiveSubmenu(activeSubmenu === item.id ? null : item.id);
      return;
    }

    if (item.onClick) {
      item.onClick();

      if (item.closeOnClick !== false) {
        onClose();
      }
    }
  };

  const handleSubmenuMouseEnter = (itemId: string) => {
    if (isTouchOrPen.current) return;

    if (submenuCloseTimeout.current) {
      window.clearTimeout(submenuCloseTimeout.current);
      submenuCloseTimeout.current = null;
    }

    if (forceOpenSubmenuId) return;

    setActiveSubmenu(itemId);
  };

  const handleSubmenuMouseLeave = () => {
    if (forceOpenSubmenuId || isTouchOrPen.current) return;

    if (submenuCloseTimeout.current) {
      window.clearTimeout(submenuCloseTimeout.current);
    }
    submenuCloseTimeout.current = window.setTimeout(() => {
      setActiveSubmenu(null);
      submenuCloseTimeout.current = null;
    }, SUBMENU_CLOSE_DELAY_MS);
  };

  if (!visible && !closing) return null;

  const openSubmenu = view.openSubmenuId
    ? view.items.find((item) => item.id === view.openSubmenuId)
    : undefined;

  const surfaceClassName = cn("context-menu", view.className, {
    "context-menu--modal-open": hasModalOpen,
    "context-menu--closing": closing,
  });

  const menuContent = (
    <>
      <div
        key={openKey}
        ref={menuRef}
        className={surfaceClassName}
        onPointerEnter={trackPointer}
        onPointerDown={trackPointer}
        style={{
          left: placement.x,
          top: placement.y,
          transformOrigin: `${placement.originX * 100}% ${placement.originY * 100}%`,
        }}
      >
        <ul className="context-menu__list">
          {view.items.map((item) => (
            <li
              key={item.id}
              className="context-menu__item-container"
              onMouseEnter={() =>
                item.submenu && handleSubmenuMouseEnter(item.id)
              }
              onMouseLeave={() => item.submenu && handleSubmenuMouseLeave()}
            >
              {item.separator && <div className="context-menu__separator" />}
              <button
                ref={(el) => {
                  rowRefs.current[item.id] = el;
                }}
                type="button"
                className={cn("context-menu__item", {
                  "context-menu__item--disabled": item.disabled,
                  "context-menu__item--danger": item.danger,
                  "context-menu__item--has-submenu": item.submenu,
                  "context-menu__item--active": openSubmenu?.id === item.id,
                })}
                onClick={() => handleItemClick(item)}
                onContextMenu={item.onContextMenu}
                disabled={item.disabled}
              >
                {item.icon && (
                  <span className="context-menu__item-icon">{item.icon}</span>
                )}
                <span className="context-menu__item-label">{item.label}</span>
                {item.trailingIcon && (
                  <span className="context-menu__item-trailing-icon">
                    {item.trailingIcon}
                  </span>
                )}
                {item.submenu && (
                  <span className="context-menu__item-arrow">▶</span>
                )}
              </button>
            </li>
          ))}
        </ul>
        {children && <div className="context-menu__content">{children}</div>}
      </div>

      {openSubmenu?.submenu && (
        <div
          key={`${openKey}-${openSubmenu.id}`}
          ref={submenuRef}
          className={cn(surfaceClassName, "context-menu__submenu")}
          style={
            {
              left: submenuPlacement.x,
              top: submenuPlacement.y,
              transformOrigin: `${submenuPlacement.originX * 100}% ${submenuPlacement.originY * 100}%`,
              "--context-menu-viewport-margin": `${MARGIN}px`,
            } as React.CSSProperties
          }
          onPointerEnter={trackPointer}
          onPointerDown={trackPointer}
          onMouseEnter={() => handleSubmenuMouseEnter(openSubmenu.id)}
          onMouseLeave={() => handleSubmenuMouseLeave()}
        >
          <ul className="context-menu__list">
            {openSubmenu.submenu.map((subItem) => (
              <li key={subItem.id} className="context-menu__item-container">
                {subItem.separator && (
                  <div className="context-menu__separator" />
                )}
                <button
                  type="button"
                  className={cn("context-menu__item", {
                    "context-menu__item--disabled": subItem.disabled,
                    "context-menu__item--danger": subItem.danger,
                  })}
                  onClick={() => handleItemClick(subItem)}
                  onContextMenu={subItem.onContextMenu}
                  disabled={subItem.disabled}
                >
                  {subItem.icon && (
                    <span className="context-menu__item-icon">
                      {subItem.icon}
                    </span>
                  )}
                  <span className="context-menu__item-label">
                    {subItem.label}
                  </span>
                  {subItem.trailingIcon && (
                    <span className="context-menu__item-trailing-icon">
                      {subItem.trailingIcon}
                    </span>
                  )}
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}
    </>
  );

  return createPortal(menuContent, document.body);
}
