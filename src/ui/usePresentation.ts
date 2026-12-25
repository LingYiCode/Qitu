// SPDX-License-Identifier: AGPL-3.0-only
import { useLayoutEffect, useRef, useState, type RefObject } from 'react';

// A modal dialog cannot request fullscreen. Use the document root and
// leave a host's existing fullscreen session untouched.
export function usePresentation(dialog: RefObject<HTMLDialogElement | null>) {
  const [active, setActive] = useState(false);
  const wanted = useRef(false);
  const phase = useRef<'idle' | 'opening' | 'owned' | 'closing'>('idle');
  const priorFocus = useRef<HTMLElement | null>(null);

  async function release() {
    if (phase.current !== 'owned' || document.fullscreenElement !== document.documentElement)
      return;
    phase.current = 'closing';
    try {
      await document.exitFullscreen();
    } catch {
      // The browser may already be dismissing fullscreen via Escape.
    }
    phase.current = document.fullscreenElement === document.documentElement ? 'owned' : 'idle';
  }
  function exit() {
    wanted.current = false;
    setActive(false);
    void release();
  }
  async function toggle() {
    if (wanted.current) return exit();
    priorFocus.current =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    wanted.current = true;
    setActive(true);
    if (phase.current !== 'idle' || document.fullscreenElement || !document.fullscreenEnabled)
      return;
    phase.current = 'opening';
    try {
      await document.documentElement.requestFullscreen({ navigationUI: 'hide' });
      if (document.fullscreenElement === document.documentElement) {
        phase.current = 'owned';
        // A second F5, Escape or unmount can precede the browser's response.
        if (!wanted.current) void release();
        return;
      }
    } catch {
      // A denied request still leaves an escapable, window-sized presentation.
    }
    phase.current = 'idle';
  }
  useLayoutEffect(() => {
    function changed() {
      if (phase.current === 'owned' && document.fullscreenElement !== document.documentElement) {
        phase.current = 'idle';
        exit();
      }
    }
    document.addEventListener('fullscreenchange', changed);
    return () => {
      document.removeEventListener('fullscreenchange', changed);
      wanted.current = false;
      void release();
    };
  }, []);
  useLayoutEffect(() => {
    const node = dialog.current!;
    if (!active) {
      if (priorFocus.current && node.contains(priorFocus.current))
        priorFocus.current.focus({ preventScroll: true });
      priorFocus.current = null;
      return;
    }
    node.focus({ preventScroll: true });
    let timer = 0;
    function wake() {
      if (node.hasAttribute('data-idle')) node.removeAttribute('data-idle');
      clearTimeout(timer);
      timer = window.setTimeout(() => node.setAttribute('data-idle', ''), 1700);
    }
    wake();
    const events = ['pointermove', 'pointerdown', 'focusin', 'wheel'];
    for (const type of events) node.addEventListener(type, wake, { passive: true });
    window.addEventListener('keydown', wake, true);
    return () => {
      clearTimeout(timer);
      node.removeAttribute('data-idle');
      for (const type of events) node.removeEventListener(type, wake);
      window.removeEventListener('keydown', wake, true);
    };
  }, [active, dialog]);
  return { active, toggle, exit };
}
