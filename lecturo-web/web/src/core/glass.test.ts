import { describe, expect, it, vi } from 'vitest';
import { GlassStore, resolveGlassMode } from './glass';

type MediaListener = () => void;

describe('glass preference', () => {
  it('defaults to full glass and follows the OS when no choice is stored', () => {
    expect(resolveGlassMode(null, false)).toBe('full');
    expect(resolveGlassMode(null, true)).toBe('reduced');
    expect(resolveGlassMode('full', true)).toBe('full');
    expect(resolveGlassMode('reduced', false)).toBe('reduced');
  });

  it('renders the full-glass snapshot on the server', () => {
    expect(new GlassStore().getServerSnapshot()).toBe('full');
  });

  it('persists an explicit choice and applies it to the document', () => {
    const store = new GlassStore();

    store.setEnabled(false);
    expect(localStorage.getItem('lecturo.glass')).toBe('reduced');
    expect(store.getSnapshot()).toBe('reduced');
    expect(document.documentElement.dataset.glass).toBe('reduced');

    store.setEnabled(true);
    expect(localStorage.getItem('lecturo.glass')).toBe('full');
    expect(store.getSnapshot()).toBe('full');
    expect(document.documentElement.dataset.glass).toBe('full');
  });

  it('tracks reduced-transparency changes until the user chooses explicitly', () => {
    const listeners = new Set<MediaListener>();
    let matches = true;
    vi.stubGlobal(
      'matchMedia',
      vi.fn(() => ({
        get matches() {
          return matches;
        },
        media: '(prefers-reduced-transparency: reduce)',
        addEventListener: (_type: string, listener: MediaListener) => listeners.add(listener),
        removeEventListener: (_type: string, listener: MediaListener) => listeners.delete(listener),
      })),
    );

    const store = new GlassStore();
    expect(store.getSnapshot()).toBe('reduced');

    const seen: string[] = [];
    const unsubscribe = store.subscribe(() => seen.push(store.getSnapshot()));

    matches = false;
    for (const listener of listeners) listener();
    expect(store.getSnapshot()).toBe('full');
    expect(seen).toContain('full');

    matches = true;
    for (const listener of listeners) listener();
    expect(store.getSnapshot()).toBe('reduced');

    store.setEnabled(true);
    expect(localStorage.getItem('lecturo.glass')).toBe('full');
    expect(store.getSnapshot()).toBe('full');

    unsubscribe();
    expect(listeners.size).toBe(0);
  });
});
