import { describe, expect, it, vi } from 'vitest';
import { LayoutStore, windowClassForWidth } from './layout';

describe('window classes', () => {
  it('uses the Material 3 breakpoints', () => {
    expect(windowClassForWidth(0)).toBe('compact');
    expect(windowClassForWidth(599)).toBe('compact');
    expect(windowClassForWidth(600)).toBe('medium');
    expect(windowClassForWidth(1023)).toBe('medium');
    expect(windowClassForWidth(1024)).toBe('expanded');
    expect(windowClassForWidth(1440)).toBe('expanded');
  });

  it('notifies only when the class changes', () => {
    const store = new LayoutStore(1440);
    const listener = vi.fn();
    store.subscribe(listener);

    expect(store.getSnapshot()).toBe('expanded');
    store.setWidth(900);
    expect(store.getSnapshot()).toBe('medium');
    expect(listener).toHaveBeenCalledTimes(1);

    store.setWidth(700);
    expect(store.getSnapshot()).toBe('medium');
    expect(listener).toHaveBeenCalledTimes(1);

    store.setWidth(390);
    expect(store.getSnapshot()).toBe('compact');
    expect(listener).toHaveBeenCalledTimes(2);
  });

  it('exposes the server snapshot as the expanded class', () => {
    expect(new LayoutStore(390).getServerSnapshot()).toBe('expanded');
  });
});
