// SPDX-License-Identifier: AGPL-3.0-only
import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
  type CSSProperties,
  type MouseEvent,
} from 'react';
import { createPortal } from 'react-dom';
import { Check, ChevronRight, Star, X, type LucideIcon } from 'lucide-react';

export function Logo({ size = 32 }: { size?: number }) {
  return (
    <svg
      className="qitu-logo"
      width={size}
      height={size}
      viewBox="0 0 32 32"
      aria-hidden="true"
      fill="none"
      stroke="#565ce5"
      strokeWidth="2.6"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d="M27 17V10a7 7 0 0 0-7-7H10a7 7 0 0 0-7 7v10a7 7 0 0 0 7 7h8M4 23l7-9 5 6 3-3 10 12" />
      <circle cx="19" cy="10" r="2" />
    </svg>
  );
}
export function IconButton({
  title,
  icon: Icon,
  onClick,
  active,
  disabled,
  size = 17,
  className = '',
}: {
  title: string;
  icon: LucideIcon;
  onClick: (e: MouseEvent<HTMLButtonElement>) => void;
  active?: boolean;
  disabled?: boolean;
  size?: number;
  className?: string;
}) {
  return (
    <button
      type="button"
      aria-label={title}
      title={title}
      aria-pressed={active}
      disabled={disabled}
      onClick={onClick}
      className={'icon-button ' + className + (active ? ' active' : '')}
    >
      <Icon size={size} />
    </button>
  );
}

type Close = () => void;
type Coords = { x: number; y: number };
export function Floating({
  point,
  opener,
  anchor,
  width = 196,
  close,
  children,
  className = '',
}: {
  point?: Coords;
  opener?: HTMLButtonElement | null;
  anchor?: DOMRect;
  width?: number;
  close: Close;
  children: ReactNode;
  className?: string;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [coords, setCoords] = useState<CSSProperties>({ visibility: 'hidden' });
  const closeRef = useRef(close);
  closeRef.current = close;
  useLayoutEffect(() => {
    const { width: w, height: h } = box.current!.getBoundingClientRect();
    let top = point?.y ?? anchor!.bottom + 6;
    if (top + h > innerHeight - 10 && anchor && anchor.top > h + 12) top = anchor.top - h - 6;
    const left = point?.x ?? (anchor!.left > innerWidth / 2 ? anchor!.right - w : anchor!.left);
    const x = Math.max(8, Math.min(innerWidth - w - 8, left));
    const y = Math.max(8, Math.min(innerHeight - h - 8, top));
    const originX = point?.x ?? anchor!.left + anchor!.width / 2;
    const originY = point?.y ?? anchor!.top + anchor!.height / 2;
    setCoords({
      top: y,
      left: x,
      transformOrigin:
        Math.max(0, Math.min(w, originX - x)) +
        'px ' +
        Math.max(0, Math.min(h, originY - y)) +
        'px',
    });
  }, [anchor, point]);
  useLayoutEffect(() => {
    const menu = box.current;
    if (coords.top !== undefined && opener?.matches(':focus-visible')) {
      menu?.querySelector<HTMLButtonElement>(':scope > .menu-item:enabled')?.focus({
        preventScroll: true,
      });
    }
    return () => {
      if (menu?.contains(document.activeElement)) opener?.focus({ preventScroll: true });
    };
  }, [coords.top, opener]);
  useEffect(() => {
    const stop = () => closeRef.current();
    const outside = (e: Event) => {
      if (!box.current?.contains(e.target as Node) && !opener?.contains(e.target as Node)) stop();
    };
    const key = (e: KeyboardEvent) => {
      if (e.isComposing) return;
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopImmediatePropagation();
        stop();
        return;
      }
      // Only a simple action list owns arrow keys. Inputs in filter popovers
      // keep native caret, slider and select navigation.
      if (
        e.ctrlKey ||
        e.altKey ||
        e.metaKey ||
        e.shiftKey ||
        !['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(e.key)
      )
        return;
      const menu = box.current;
      if (!menu) return;
      const items = [...menu.querySelectorAll<HTMLButtonElement>(':scope > .menu-item:enabled')];
      const index = items.findIndex((item) => item === document.activeElement);
      if (!items.length || (index < 0 && document.activeElement !== opener)) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      const last = items.length - 1;
      if (e.key === 'Home') items[0].focus();
      else if (e.key === 'End') items[last].focus();
      else if (e.key === 'ArrowDown') items[index === last ? 0 : index + 1].focus();
      else items[index <= 0 ? last : index - 1].focus();
    };
    window.addEventListener('pointerdown', outside, true);
    window.addEventListener('resize', stop);
    window.addEventListener('keydown', key, true);
    return () => {
      window.removeEventListener('pointerdown', outside, true);
      window.removeEventListener('resize', stop);
      window.removeEventListener('keydown', key, true);
    };
  }, [opener]);
  return createPortal(
    <div
      ref={box}
      className={'floating ' + className}
      data-positioned={coords.top !== undefined}
      style={{ width, ...coords }}
      onClick={(e) => e.stopPropagation()}
      onContextMenu={(e) => e.preventDefault()}
    >
      {children}
    </div>,
    opener?.closest('dialog') ?? document.body,
  );
}
export function Popup({
  title,
  trigger,
  children,
  width,
  buttonClass = 'icon-button',
  disabled = false,
}: {
  title: string;
  trigger: ReactNode;
  children: (close: Close) => ReactNode;
  width?: number;
  buttonClass?: string;
  disabled?: boolean;
}) {
  const opener = useRef<HTMLButtonElement>(null);
  const [anchor, setAnchor] = useState<DOMRect>();
  const close = () => setAnchor(undefined);
  return (
    <>
      <button
        type="button"
        title={title}
        aria-label={title}
        ref={opener}
        aria-expanded={!!anchor}
        disabled={disabled}
        className={buttonClass + (anchor ? ' is-open' : '')}
        onClick={(e) => {
          e.stopPropagation();
          setAnchor(anchor ? undefined : e.currentTarget.getBoundingClientRect());
        }}
      >
        {trigger}
      </button>
      {anchor && (
        <Floating opener={opener.current} close={close} width={width} anchor={anchor}>
          {children(close)}
        </Floating>
      )}
    </>
  );
}
export function MenuItem({
  icon: Icon,
  checked,
  children,
  onClick,
  danger,
  shortcut,
  disabled,
}: {
  icon?: LucideIcon;
  checked?: boolean;
  children: ReactNode;
  onClick: () => void;
  danger?: boolean;
  shortcut?: string;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      className={'menu-item' + (danger ? ' danger' : '')}
      aria-pressed={checked}
      onClick={onClick}
      disabled={disabled}
    >
      {Icon && <Icon size={16} />}
      <span>{children}</span>
      {shortcut && <kbd>{shortcut}</kbd>}
      {checked && <Check className="accent" size={15} />}
    </button>
  );
}
export function Group({
  label,
  tools,
  children,
  initial = true,
  reveal,
}: {
  label: string;
  tools?: ReactNode;
  children: ReactNode;
  initial?: boolean;
  reveal?: string;
}) {
  const [open, setOpen] = useState(initial);
  useLayoutEffect(() => {
    if (reveal) setOpen(true);
  }, [reveal]);
  return (
    <section className="nav-group">
      <div className="group-heading">
        <button type="button" aria-expanded={open} onClick={() => setOpen(!open)}>
          <ChevronRight size={13} className={open ? 'turned' : ''} />
          {label}
        </button>
        {tools}
      </div>
      {open && children}
    </section>
  );
}
export function Rating({
  value,
  set,
  small = false,
}: {
  value: number;
  set?: (rating: number) => void;
  small?: boolean;
}) {
  return (
    <div className={'rating' + (small ? ' small' : '')}>
      {[1, 2, 3, 4, 5].map((n) => {
        const filled = n <= value;
        const icon = <Star size={small ? 12 : 18} />;
        return set ? (
          <button
            type="button"
            key={n}
            aria-label={n + ' 星'}
            aria-pressed={n === value}
            title={n + ' 星'}
            className={filled ? 'filled' : ''}
            onClick={() => set(n === value ? 0 : n)}
          >
            {icon}
          </button>
        ) : (
          <span key={n} className={filled ? 'filled' : ''}>
            {icon}
          </span>
        );
      })}
    </div>
  );
}
export function Modal({
  title,
  children,
  close,
}: {
  title: string;
  children: ReactNode;
  close: Close;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  useLayoutEffect(() => {
    const node = dialog.current!;
    node.showModal();
    const input = node.querySelector<HTMLInputElement>('input[type="text"]');
    if (input) {
      input.focus();
      input.select();
    }
    return () => node.close();
  }, []);
  return (
    <dialog
      ref={dialog}
      className="dialog"
      aria-label={title}
      onCancel={(e) => {
        e.preventDefault();
        close();
      }}
      onClick={(e) => {
        if (e.target === dialog.current) close();
      }}
    >
      <div className="dialog-body">
        <div className="dialog-heading">
          <h2>{title}</h2>
          <IconButton title="关闭" icon={X} onClick={close} />
        </div>
        {children}
      </div>
    </dialog>
  );
}
