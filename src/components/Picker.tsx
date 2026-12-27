import {
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
} from "react";
import { createPortal } from "react-dom";

export interface PickerOption {
  value: string;
  label: string;
}

interface PickerProps {
  value: string;
  options: PickerOption[];
  onChange: (value: string) => void;
  ariaLabel: string;
  align?: "start" | "end";
  disabled?: boolean;
}

const MENU_GAP = 6;
const VIEWPORT_MARGIN = 8;
const MENU_MAX_HEIGHT = 280;
const MIN_SPACE_BELOW = 180;

interface MenuPosition {
  left: number;
  top?: number;
  bottom?: number;
  minWidth: number;
  maxHeight: number;
  placement: "down" | "up";
}

/**
 * A listbox that renders its menu in a portal with fixed positioning.
 *
 * The previous implementation rendered the menu inside the card, so
 * `overflow: hidden` on `.composer` (and the scrolling `.app-main`) clipped it
 * whenever the trigger sat near the card or viewport edge. A portaled, measured
 * menu can never be clipped and flips above the trigger when space runs out.
 */
export function Picker({
  value,
  options,
  onChange,
  ariaLabel,
  align = "start",
  disabled,
}: PickerProps) {
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(-1);
  const [position, setPosition] = useState<MenuPosition | null>(null);
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const menuRef = useRef<HTMLUListElement | null>(null);
  const listId = useId();
  const current = options.find((option) => option.value === value) ?? options[0];

  const close = useCallback((restoreFocus: boolean) => {
    setOpen(false);
    setPosition(null);
    if (restoreFocus) triggerRef.current?.focus();
  }, []);

  const place = useCallback(() => {
    const trigger = triggerRef.current;
    if (!trigger) return;
    const rect = trigger.getBoundingClientRect();
    const menu = menuRef.current;
    const viewportWidth = window.innerWidth;
    const viewportHeight = window.innerHeight;
    const availableWidth = Math.max(120, viewportWidth - VIEWPORT_MARGIN * 2);
    const minWidth = Math.min(Math.max(rect.width, 104), availableWidth);

    const naturalWidth = menu
      ? Math.max(minWidth, Math.min(menu.scrollWidth, availableWidth))
      : minWidth;
    const maxHeight = Math.min(
      MENU_MAX_HEIGHT,
      Math.max(120, viewportHeight - VIEWPORT_MARGIN * 2),
    );
    const measuredHeight = menu
      ? Math.min(menu.scrollHeight, maxHeight)
      : maxHeight;

    const spaceBelow = viewportHeight - rect.bottom - VIEWPORT_MARGIN;
    const spaceAbove = rect.top - VIEWPORT_MARGIN;
    const placement: "down" | "up" =
      spaceBelow < Math.min(measuredHeight, MIN_SPACE_BELOW) &&
      spaceAbove > spaceBelow
        ? "up"
        : "down";

    const rtl = getComputedStyle(trigger).direction === "rtl";
    const alignToInlineStart = align === "start" ? !rtl : rtl;
    const rawLeft = alignToInlineStart
      ? rect.left + rect.width - naturalWidth
      : rect.left;
    const left = Math.max(
      VIEWPORT_MARGIN,
      Math.min(rawLeft, viewportWidth - VIEWPORT_MARGIN - naturalWidth),
    );

    setPosition({
      left,
      minWidth: naturalWidth,
      maxHeight,
      placement,
      ...(placement === "up"
        ? { bottom: viewportHeight - rect.top + MENU_GAP }
        : { top: rect.bottom + MENU_GAP }),
    });
  }, [align]);

  // Measure before paint so the menu never flashes at the wrong spot.
  useLayoutEffect(() => {
    if (!open) return;
    place();
  }, [open, place, options.length]);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (event: PointerEvent) => {
      const target = event.target as Node;
      if (triggerRef.current?.contains(target) || menuRef.current?.contains(target)) {
        return;
      }
      close(false);
    };
    const onScroll = () => close(false);
    const onResize = () => place();
    // Escape belongs to the open menu even when focus is elsewhere (for
    // example after opening it with a mouse click). Capturing it here stops
    // windows and dialogs behind the picker from closing at the same time.
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      close(true);
    };
    document.addEventListener("pointerdown", onPointerDown, true);
    document.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("scroll", onScroll, true);
    window.addEventListener("resize", onResize);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown, true);
      document.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("resize", onResize);
    };
  }, [open, close, place]);

  const selectedIndex = options.findIndex((option) => option.value === value);

  const openMenu = useCallback(() => {
    if (disabled || !options.length) return;
    setActive(selectedIndex >= 0 ? selectedIndex : 0);
    setOpen(true);
  }, [disabled, options.length, selectedIndex]);

  const choose = useCallback(
    (index: number) => {
      const option = options[index];
      if (!option) return;
      onChange(option.value);
      close(true);
    },
    [close, onChange, options],
  );

  const onTriggerKeyDown = (event: ReactKeyboardEvent<HTMLButtonElement>) => {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      if (!open) {
        openMenu();
      } else {
        setActive((index) =>
          event.key === "ArrowDown"
            ? Math.min(options.length - 1, index + 1)
            : Math.max(0, index - 1),
        );
        menuRef.current?.focus();
      }
      return;
    }
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      if (open) close(true);
      else openMenu();
    }
  };

  const onMenuKeyDown = (event: ReactKeyboardEvent<HTMLUListElement>) => {
    switch (event.key) {
      case "Escape":
        event.preventDefault();
        event.stopPropagation();
        close(true);
        break;
      case "ArrowDown":
        event.preventDefault();
        setActive((index) => Math.min(options.length - 1, index + 1));
        break;
      case "ArrowUp":
        event.preventDefault();
        setActive((index) => Math.max(0, index - 1));
        break;
      case "Home":
        event.preventDefault();
        setActive(0);
        break;
      case "End":
        event.preventDefault();
        setActive(options.length - 1);
        break;
      case "Enter":
        event.preventDefault();
        choose(active);
        break;
      case "Tab":
        close(false);
        break;
      case " ":
        event.preventDefault();
        choose(active);
        break;
      default:
        break;
    }
  };

  // Keep the highlighted option visible without scrolling the page.
  useEffect(() => {
    if (!open || active < 0) return;
    const menu = menuRef.current;
    const option = menu?.querySelectorAll<HTMLElement>("[role=option]")[active];
    option?.scrollIntoView({ block: "nearest" });
  }, [active, open]);

  const menu =
    open && position
      ? createPortal(
          <ul
            ref={menuRef}
            id={listId}
            className={`picker-menu floating ${position.placement}`}
            role="listbox"
            aria-label={ariaLabel}
            tabIndex={-1}
            onKeyDown={onMenuKeyDown}
            style={{
              left: `${position.left}px`,
              top: position.top === undefined ? undefined : `${position.top}px`,
              bottom:
                position.bottom === undefined ? undefined : `${position.bottom}px`,
              minWidth: `${position.minWidth}px`,
              maxHeight: `${position.maxHeight}px`,
            }}
          >
            {options.map((option, index) => (
              <li key={option.value}>
                <button
                  type="button"
                  role="option"
                  id={`${listId}-${index}`}
                  aria-selected={option.value === value}
                  className={option.value === value ? "active" : ""}
                  onPointerEnter={() => setActive(index)}
                  onClick={() => choose(index)}
                >
                  {option.label}
                </button>
              </li>
            ))}
          </ul>,
          document.body,
        )
      : null;

  return (
    <div className="picker">
      <button
        ref={triggerRef}
        type="button"
        className={open ? "picker-trigger open" : "picker-trigger"}
        onClick={() => (open ? close(false) : openMenu())}
        onKeyDown={onTriggerKeyDown}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={open ? listId : undefined}
        aria-label={ariaLabel}
        disabled={disabled}
      >
        <span>{current?.label ?? value}</span>
        <svg viewBox="0 0 12 8" width="9" height="6" aria-hidden="true">
          <path
            d="M1 1.5 6 6.5l5-5"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.6"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </svg>
      </button>
      {menu}
    </div>
  );
}
