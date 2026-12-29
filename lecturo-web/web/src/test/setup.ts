import { cleanup } from '@testing-library/react';
import { afterEach, vi } from 'vitest';
import { glassStore } from '../core/glass';
import { layoutStore } from '../core/layout';
import { sessionStore } from '../core/session';

if (typeof globalThis.ResizeObserver === 'undefined') {
  class ResizeObserverStub implements ResizeObserver {
    observe(): void {}
    unobserve(): void {}
    disconnect(): void {}
  }
  globalThis.ResizeObserver = ResizeObserverStub;
}

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  sessionStore.reset();
  layoutStore.setWidth(1024);
  try {
    localStorage.clear();
  } catch {
    /* no storage in this environment */
  }
  glassStore.reset();
  if (typeof document !== 'undefined') {
    document.documentElement.removeAttribute('data-glass');
  }
});
