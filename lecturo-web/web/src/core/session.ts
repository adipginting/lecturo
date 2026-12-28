import { useSyncExternalStore } from 'react';
import { api, ApiError, type UserDto } from './api';

export interface SessionApi {
  me(): Promise<UserDto>;
  login(email: string, password: string): Promise<UserDto>;
  register(email: string, password: string): Promise<UserDto>;
  logout(): Promise<void>;
}

export interface SessionState {
  readonly user: UserDto | null;
  readonly loaded: boolean;
}

const EMPTY_SESSION: SessionState = { user: null, loaded: false };

export class SessionStore {
  private state: SessionState = EMPTY_SESSION;
  private readonly listeners = new Set<() => void>();
  private pending: Promise<UserDto | null> | null = null;

  constructor(private readonly client: SessionApi = api) {}

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };

  getSnapshot = (): SessionState => this.state;

  getServerSnapshot = (): SessionState => EMPTY_SESSION;

  private setState(next: SessionState): void {
    this.state = next;
    for (const listener of this.listeners) listener();
  }

  /** Loads the session once; returns the user if signed in. */
  async ensureLoaded(): Promise<UserDto | null> {
    if (this.state.loaded) return this.state.user;
    if (!this.pending) {
      this.pending = this.load().finally(() => {
        this.pending = null;
      });
    }
    return this.pending;
  }

  private async load(): Promise<UserDto | null> {
    try {
      const user = await this.client.me();
      this.setState({ user, loaded: true });
      return user;
    } catch (error) {
      if (!(error instanceof ApiError) || error.status !== 401) {
        console.error('session: could not load', error);
      }
      this.setState({ user: null, loaded: true });
      return null;
    }
  }

  async login(email: string, password: string): Promise<void> {
    const user = await this.client.login(email, password);
    this.setState({ user, loaded: true });
  }

  async register(email: string, password: string): Promise<void> {
    const user = await this.client.register(email, password);
    this.setState({ user, loaded: true });
  }

  async logout(): Promise<void> {
    await this.client.logout();
    this.setState({ user: null, loaded: true });
  }

  /** Forget the cached session (used by tests). */
  reset(): void {
    this.pending = null;
    this.setState(EMPTY_SESSION);
  }
}

export const sessionStore = new SessionStore();

export function useSession(): SessionState {
  return useSyncExternalStore(
    sessionStore.subscribe,
    sessionStore.getSnapshot,
    sessionStore.getServerSnapshot,
  );
}
