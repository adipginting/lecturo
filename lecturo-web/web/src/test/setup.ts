import { cleanup } from '@testing-library/react';
import { afterEach, vi } from 'vitest';
import { i18nStore } from '../core/i18n';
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
  i18nStore.setLocale('en');
  try {
    localStorage.clear();
  } catch {
    /* no storage in this environment */
  }
});
