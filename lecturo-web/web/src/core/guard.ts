import { redirect } from 'react-router';
import type { UserDto } from './api';
import { sessionStore, type SessionStore } from './session';

/**
 * Auth guard for protected route client loaders: resolves the session once
 * and sends unauthenticated visitors to the sign-in screen.
 */
export async function requireUser(
  store: Pick<SessionStore, 'ensureLoaded'> = sessionStore,
): Promise<UserDto> {
  const user = await store.ensureLoaded();
  if (!user) throw redirect('/login');
  return user;
}
