import { useSyncExternalStore } from 'react';

export type WindowClass = 'compact' | 'medium' | 'expanded';

/** Material 3 window size classes: compact <600, medium 600–1023, expanded ≥1024. */
export function windowClassForWidth(width: number): WindowClass {
  return width >= 1024 ? 'expanded' : width >= 600 ? 'medium' : 'compact';
}

export class LayoutStore {
  private width: number;
  private currentClass: WindowClass;
  private readonly listeners = new Set<() => void>();
  private detach: (() => void) | null = null;

  constructor(initialWidth = typeof window === 'undefined' ? 1440 : window.innerWidth) {
    this.width = initialWidth;
    this.currentClass = windowClassForWidth(initialWidth);
  }

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    if (!this.detach && typeof window !== 'undefined') {
      const onResize = () => this.setWidth(window.innerWidth);
      window.addEventListener('resize', onResize);
      this.detach = () => window.removeEventListener('resize', onResize);
    }
    return () => {
      this.listeners.delete(listener);
      if (this.listeners.size === 0 && this.detach) {
        this.detach();
        this.detach = null;
      }
    };
  };

  getSnapshot = (): WindowClass => this.currentClass;

  getServerSnapshot = (): WindowClass => 'expanded';

  /** Update the width (browser resize, or a test). Notifies only when the class changes. */
  setWidth(width: number): void {
    this.width = width;
    const next = windowClassForWidth(width);
    if (next === this.currentClass) return;
    this.currentClass = next;
    for (const listener of this.listeners) listener();
  }

  get currentWidth(): number {
    return this.width;
  }
}

export const layoutStore = new LayoutStore();

export function useWindowClass(): WindowClass {
  return useSyncExternalStore(
    layoutStore.subscribe,
    layoutStore.getSnapshot,
    layoutStore.getServerSnapshot,
  );
}
