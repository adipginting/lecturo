import { createHash, randomBytes } from 'node:crypto';
import type { Pool } from 'pg';
import type { Queryable } from './users';

export const SESSION_COOKIE = 'lecturo_session';
export const CSRF_COOKIE = 'lecturo_csrf';
export const SESSION_TTL_MS = 30 * 24 * 60 * 60 * 1000;

/** A resolved server-side session. Only a SHA-256 hash of the token is stored. */
export interface Session {
  readonly userId: string;
  readonly csrfToken: string;
  readonly expiresAt: Date;
}

export interface CreatedSession {
  readonly token: string;
  readonly csrfToken: string;
  readonly expiresAt: Date;
}

export interface SessionRepository {
  create(userId: string): Promise<CreatedSession>;
  /** Resolves a cookie token; null when unknown or expired (expired rows are deleted). */
  get(token: string): Promise<Session | null>;
  delete(token: string): Promise<void>;
}

/** 32 random bytes, base64url without padding. */
export function randomToken(): string {
  return randomBytes(32).toString('base64url');
}

/** The hex SHA-256 stored in `sessions.token_hash`. */
export function hashSessionToken(token: string): string {
  return createHash('sha256').update(token, 'utf8').digest('hex');
}

function asDate(value: unknown): Date {
  return value instanceof Date ? value : new Date(String(value));
}

/** Postgres-backed sessions. */
export class PgSessionRepository implements SessionRepository {
  constructor(private readonly pool: Queryable) {}

  async create(userId: string): Promise<CreatedSession> {
    const token = randomToken();
    const csrfToken = randomToken();
    const expiresAt = new Date(Date.now() + SESSION_TTL_MS);
    await this.pool.query(
      `insert into sessions (token_hash, user_id, csrf_token, expires_at)
       values ($1, $2, $3, $4)`,
      [hashSessionToken(token), userId, csrfToken, expiresAt],
    );

    // Opportunistic cleanup of this user's expired sessions (best effort).
    try {
      await this.pool.query(`delete from sessions where user_id = $1 and expires_at < now()`, [
        userId,
      ]);
    } catch {
      /* cleanup must not fail sign-in */
    }
    return { token, csrfToken, expiresAt };
  }

  async get(token: string): Promise<Session | null> {
    const tokenHash = hashSessionToken(token);
    const result = await this.pool.query(
      `select user_id::text, csrf_token, expires_at
       from sessions where token_hash = $1`,
      [tokenHash],
    );
    const row = result.rows[0];
    if (!row) return null;
    const expiresAt = asDate(row['expires_at']);
    if (Date.now() > expiresAt.getTime()) {
      try {
        await this.pool.query(`delete from sessions where token_hash = $1`, [tokenHash]);
      } catch {
        /* the row stays expired; still treat as signed out */
      }
      return null;
    }
    return {
      userId: String(row['user_id']),
      csrfToken: String(row['csrf_token']),
      expiresAt,
    };
  }

  async delete(token: string): Promise<void> {
    await this.pool.query(`delete from sessions where token_hash = $1`, [hashSessionToken(token)]);
  }
}

export function createSessionRepository(pool: Pool | Queryable): SessionRepository {
  return new PgSessionRepository(pool as Queryable);
}
