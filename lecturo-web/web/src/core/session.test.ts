import { describe, expect, it, vi } from 'vitest';
import { ApiError, type UserDto } from './api';
import { SessionStore, type SessionApi } from './session';

const user: UserDto = {
  id: 'u1',
  email: 'reader@example.com',
  createdAt: '2026-12-28T00:00:00Z',
};

function apiStub(overrides: Partial<SessionApi> = {}): SessionApi {
  return {
    me: vi.fn(async () => user),
    login: vi.fn(async () => user),
    register: vi.fn(async () => user),
    logout: vi.fn(async () => {}),
    ...overrides,
  };
}

describe('SessionStore', () => {
  it('loads /auth/me once and shares the pending request', async () => {
    const api = apiStub();
    const store = new SessionStore(api);

    const [first, second] = await Promise.all([store.ensureLoaded(), store.ensureLoaded()]);
    expect(first).toEqual(user);
    expect(second).toEqual(user);
    expect(await store.ensureLoaded()).toEqual(user);
    expect(api.me).toHaveBeenCalledTimes(1);
    expect(store.getSnapshot()).toEqual({ user, loaded: true });
  });

  it('treats a 401 as signed out without logging an error', async () => {
    const consoleError = vi.spyOn(console, 'error').mockImplementation(() => {});
    const store = new SessionStore(
      apiStub({
        me: vi.fn(async () => {
          throw new ApiError(401, 'unauthorized', 'Sign in to continue.');
        }),
      }),
    );

    expect(await store.ensureLoaded()).toBeNull();
    expect(store.getSnapshot()).toEqual({ user: null, loaded: true });
    expect(consoleError).not.toHaveBeenCalled();
  });

  it('treats any other failure as signed out and reports it', async () => {
    const consoleError = vi.spyOn(console, 'error').mockImplementation(() => {});
    const store = new SessionStore(
      apiStub({
        me: vi.fn(async () => {
          throw new Error('network down');
        }),
      }),
    );

    expect(await store.ensureLoaded()).toBeNull();
    expect(store.getSnapshot()).toEqual({ user: null, loaded: true });
    expect(consoleError).toHaveBeenCalled();
  });

  it('updates the state on login, register and logout', async () => {
    const api = apiStub();
    const store = new SessionStore(api);

    await store.login('reader@example.com', 'long-enough-password');
    expect(api.login).toHaveBeenCalledWith('reader@example.com', 'long-enough-password');
    expect(store.getSnapshot()).toEqual({ user, loaded: true });

    await store.logout();
    expect(api.logout).toHaveBeenCalledTimes(1);
    expect(store.getSnapshot()).toEqual({ user: null, loaded: true });

    await store.register('reader@example.com', 'long-enough-password');
    expect(api.register).toHaveBeenCalledWith('reader@example.com', 'long-enough-password');
    expect(store.getSnapshot()).toEqual({ user, loaded: true });
  });

  it('notifies subscribers and stops after unsubscribe', async () => {
    const api = apiStub();
    const store = new SessionStore(api);
    const listener = vi.fn();
    const unsubscribe = store.subscribe(listener);

    await store.login('reader@example.com', 'long-enough-password');
    expect(listener).toHaveBeenCalledTimes(1);

    unsubscribe();
    await store.logout();
    expect(listener).toHaveBeenCalledTimes(1);
  });

  it('resets to an unloaded signed-out state', async () => {
    const store = new SessionStore(apiStub());
    await store.ensureLoaded();
    expect(store.getSnapshot().loaded).toBe(true);

    store.reset();
    expect(store.getSnapshot()).toEqual({ user: null, loaded: false });
  });
});
