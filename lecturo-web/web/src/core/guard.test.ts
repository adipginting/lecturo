import { describe, expect, it } from 'vitest';
import type { UserDto } from './api';
import { requireUser } from './guard';

const user: UserDto = {
  id: 'u1',
  email: 'reader@example.com',
  createdAt: '2026-12-28T00:00:00Z',
};

describe('auth guard', () => {
  it('returns the signed-in user', async () => {
    const store = { ensureLoaded: async () => user };
    await expect(requireUser(store)).resolves.toEqual(user);
  });

  it('redirects to /login when there is no session', async () => {
    const store = { ensureLoaded: async () => null };
    let caught: unknown;
    try {
      await requireUser(store);
    } catch (error) {
      caught = error;
    }

    expect(caught).toBeInstanceOf(Response);
    const response = caught as Response;
    expect(response.status).toBe(302);
    expect(response.headers.get('Location')).toBe('/login');
  });
});
