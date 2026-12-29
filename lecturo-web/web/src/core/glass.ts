import { useEffect, useSyncExternalStore } from 'react';
import { readGlassPreference, writeGlassPreference, type GlassPreference } from './storage';

export type GlassMode = 'full' | 'reduced';

/** OS-level accessibility preference; the persisted choice overrides it. */
export const REDUCED_TRANSPARENCY_QUERY = '(prefers-reduced-transparency: reduce)';

function reducedTransparencyQuery(): MediaQueryList | null {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return null;
  return window.matchMedia(REDUCED_TRANSPARENCY_QUERY);
}

/** Explicit choice wins; with no choice, follow the OS. Default is full glass. */
export function resolveGlassMode(
  preference: GlassPreference | null,
  prefersReducedTransparency: boolean,
): GlassMode {
  return preference ?? (prefersReducedTransparency ? 'reduced' : 'full');
}

/** Applies the resolved mode to `<html data-glass>`; CSS does the rest. */
export function applyGlassMode(mode: GlassMode): void {
  if (typeof document === 'undefined') return;
  document.documentElement.dataset.glass = mode;
}

/**
 * Client-side appearance store. The HTML data attribute is set in an effect by
 * the root route; the stored preference is read at client startup, never on the
 * server, so SSR output stays identical and hydration does not mismatch.
 */
export class GlassStore {
  private mode: GlassMode = 'full';
  private media: MediaQueryList | null = null;
  private attached = false;
  private readonly listeners = new Set<() => void>();

  constructor() {
    this.refresh();
  }

  private readonly handleMediaChange = (): void => {
    this.refresh();
  };

  private refresh(): void {
    const media = this.media ?? reducedTransparencyQuery();
    const next = resolveGlassMode(readGlassPreference(), media?.matches ?? false);
    if (next === this.mode) return;
    this.mode = next;
    for (const listener of this.listeners) listener();
  }

  private attach(): void {
    if (this.attached) return;
    this.attached = true;
    this.media = reducedTransparencyQuery();
    if (this.media) {
      if (typeof this.media.addEventListener === 'function') {
        this.media.addEventListener('change', this.handleMediaChange);
      } else if (typeof this.media.addListener === 'function') {
        this.media.addListener(this.handleMediaChange);
      }
    }
    this.refresh();
  }

  private detach(): void {
    if (!this.attached) return;
    this.attached = false;
    if (this.media) {
      if (typeof this.media.removeEventListener === 'function') {
        this.media.removeEventListener('change', this.handleMediaChange);
      } else if (typeof this.media.removeListener === 'function') {
        this.media.removeListener(this.handleMediaChange);
      }
    }
    this.media = null;
  }

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    if (this.listeners.size === 1) this.attach();
    else this.refresh();
    return () => {
      this.listeners.delete(listener);
      if (this.listeners.size === 0) this.detach();
    };
  };

  getSnapshot = (): GlassMode => this.mode;

  getServerSnapshot = (): GlassMode => 'full';

  /** Persist an explicit choice and apply it immediately. */
  setEnabled(enabled: boolean): void {
    writeGlassPreference(enabled ? 'full' : 'reduced');
    this.refresh();
    applyGlassMode(this.mode);
  }

  /** Test helper: forget media listeners and re-read stored state. */
  reset(): void {
    this.detach();
    this.mode = resolveGlassMode(
      readGlassPreference(),
      reducedTransparencyQuery()?.matches ?? false,
    );
    for (const listener of this.listeners) listener();
  }
}

export const glassStore = new GlassStore();

export function useGlassMode(): GlassMode {
  return useSyncExternalStore(
    glassStore.subscribe,
    glassStore.getSnapshot,
    glassStore.getServerSnapshot,
  );
}

/** Keeps `<html data-glass>` in sync with the store. Used by the root route. */
export function useGlassAttribute(): GlassMode {
  const mode = useGlassMode();
  useEffect(() => {
    applyGlassMode(mode);
  }, [mode]);
  return mode;
}
