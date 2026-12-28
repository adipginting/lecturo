import type { Pool } from 'pg';
import { argon2PasswordHasher, type PasswordHasher } from '../passwords';
import {
  createSessionRepository,
  type CreatedSession,
  type Session,
  type SessionRepository,
} from './sessions';
import { createUserRepository, type User, type UserRepository } from './users';
import { IdentityError, invalidCredentials, normalizeEmail, validatePassword } from './validation';

export interface IdentityDeps {
  readonly users: UserRepository;
  readonly sessions: SessionRepository;
  readonly hasher: PasswordHasher;
}

export interface AuthResult {
  readonly user: User;
  readonly session: CreatedSession;
}

/**
 * Identity use cases: register, login, logout and session/user lookup over
 * repository ports.
 */
export class IdentityService {
  private readonly users: UserRepository;
  private readonly sessions: SessionRepository;
  private readonly hasher: PasswordHasher;

  constructor(deps: IdentityDeps) {
    this.users = deps.users;
    this.sessions = deps.sessions;
    this.hasher = deps.hasher;
  }

  async register(rawEmail: string, password: string): Promise<AuthResult> {
    const email = normalizeEmail(rawEmail);
    validatePassword(password);
    const passwordHash = await this.hasher.hash(password);
    const user = await this.users.create(email, passwordHash);
    const session = await this.sessions.create(user.id);
    return { user, session };
  }

  /**
   * Verifies credentials and signs in. A wrong email and a wrong password are
   * the same `invalid_credentials` error.
   */
  async login(rawEmail: string, password: string): Promise<AuthResult> {
    let email: string;
    try {
      email = normalizeEmail(rawEmail);
    } catch {
      throw invalidCredentials();
    }

    let found: Awaited<ReturnType<UserRepository['findByEmail']>>;
    try {
      found = await this.users.findByEmail(email);
    } catch {
      // Every FindByEmail failure maps to invalid credentials.
      throw invalidCredentials();
    }
    if (!found) throw invalidCredentials();

    let ok = false;
    try {
      ok = await this.hasher.verify(found.passwordHash, password);
    } catch {
      ok = false;
    }
    if (!ok) throw invalidCredentials();

    const session = await this.sessions.create(found.user.id);
    return { user: found.user, session };
  }

  /** Ends a session (idempotent). */
  async logout(token: string): Promise<void> {
    await this.sessions.delete(token);
  }

  /** Resolves a cookie token; null when unknown or expired. */
  async session(token: string): Promise<Session | null> {
    return this.sessions.get(token);
  }

  /** Loads an account by id; null when it no longer exists. */
  async user(id: string): Promise<User | null> {
    return this.users.findByID(id);
  }
}

/** Builds the Postgres-backed identity service for a pool. */
export function createIdentityService(pool: Pool): IdentityService {
  return new IdentityService({
    users: createUserRepository(pool),
    sessions: createSessionRepository(pool),
    hasher: argon2PasswordHasher,
  });
}

/**
 * The dependency surface needed to find the identity service. ServerContext
 * satisfies it; tests may inject a fast/in-memory service via `identity`.
 */
export interface IdentitySource {
  readonly pool: Pool | null;
  readonly identity?: IdentityService | null;
}

/** Returns the injected identity service, or the Postgres-backed one when a pool exists. */
export function identityServiceFor(source: IdentitySource): IdentityService | null {
  if (source.identity !== undefined) return source.identity;
  return source.pool ? createIdentityService(source.pool) : null;
}

export { IdentityError };
